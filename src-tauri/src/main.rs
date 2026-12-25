// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! WT Companion desktop app: runs the engine + local server, opens the
//! dashboard, and shows a transparent, click-through overlay on top of the game
//! (run War Thunder in borderless/windowed mode). Lives in the system tray.
//!
//! One copy at a time: starting it again (desktop shortcut, Start menu) brings
//! the running copy's dashboard to the front instead of starting a second engine
//! that would record every battle twice.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_updater::{Update, UpdaterExt};
use wt_core::config::{app_dir, Config};
use wt_core::update::{may_install, Moment, Step, Tried, UpdateInfo, JUST_OPENED};
use wt_core::Engine;

struct AppState {
    engine: Engine,
    port: u16,
}

/// The tray's "Hide/Show overlay" item, so the hotkey can keep its text in step.
struct ToggleItem(MenuItem<tauri::Wry>);

/// The tray's update item: "Check for updates", or "Install update X" once one is found.
struct UpdateItem(MenuItem<tauri::Wry>);

/// A download or an install is running.
static UPDATING: AtomicBool = AtomicBool::new(false);

/// An update button was clicked while the automatic download was running.
static INSTALL_NOW: AtomicBool = AtomicBool::new(false);

/// An update that is downloaded and waits for a good moment to install.
static READY: Mutex<Option<(Update, Vec<u8>)>> = Mutex::new(None);

fn take_ready() -> Option<(Update, Vec<u8>)> {
    READY.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// When you last opened the app: its start, the shortcut or the tray icon.
static OPENED: Mutex<Option<Instant>> = Mutex::new(None);

fn since_opened() -> Duration {
    OPENED.lock().unwrap_or_else(PoisonError::into_inner).map_or(Duration::MAX, |t| t.elapsed())
}

/// After this long without a key or the mouse, nobody is using the dashboard.
const AWAY: Duration = Duration::from_secs(60);

/// How long nobody has touched the keyboard or the mouse.
#[cfg(windows)]
fn untouched() -> Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `last` is a valid LASTINPUTINFO with its size filled in, as the call wants.
    let ms = unsafe { (GetLastInputInfo(&mut last) != 0).then(|| GetTickCount().wrapping_sub(last.dwTime)) };
    Duration::from_millis(ms.unwrap_or(0).into())
}

#[cfg(not(windows))]
fn untouched() -> Duration {
    Duration::ZERO
}

/// You opened the app: show the dashboard, and look for an update right then.
fn opened(app: &AppHandle) {
    *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    app.state::<AppState>().engine.check_update.notify_one();
    open_dashboard(app);
}

const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

/// Look for a newer release on GitHub (`plugins.updater` in tauri.conf.json): at
/// start, every half hour, whenever you open the app and when the dashboard asks.
/// What it finds is installed when that disturbs nobody (`auto_update`); the tray
/// item and the dashboard offer it too, for right now.
fn start_update_checks(app: AppHandle, engine: Engine) {
    *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    set_update(&app, Step::Checking, None, false);
    {
        let (app, engine) = (app.clone(), engine.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                engine.install_update.notified().await;
                install_update(app.clone()).await;
            }
        });
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        loop {
            if let Some(u) = check_update(&app).await {
                if engine.config().auto_update {
                    auto_update(&app, &engine, u).await;
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(CHECK_EVERY) => {}
                _ = engine.check_update.notified() => {}
            }
        }
    });
}

/// The one place the updater says where it is: to the dashboard and on the tray.
fn set_update(app: &AppHandle, step: Step, version: Option<&str>, by_itself: bool) {
    app.state::<AppState>().engine.set_update(UpdateInfo { step, version: version.map(Into::into), by_itself });
    let v = version.unwrap_or_default();
    let (text, enabled) = match step {
        Step::Off => ("Check for updates".into(), true),
        Step::Checking => ("Checking for updates…".into(), false),
        Step::Current => ("Up to date (check again)".into(), true),
        Step::Available | Step::Ready => (format!("Install update {v}"), true),
        Step::Downloading => (format!("Downloading update {v}…"), false),
        Step::Installing => (format!("Installing update {v}…"), false),
        Step::Failed if version.is_some() => ("Update failed (try again)".into(), true),
        Step::Failed => ("Update check failed (try again)".into(), true),
    };
    if let Some(item) = app.try_state::<UpdateItem>() {
        let _ = item.0.set_text(text);
        let _ = item.0.set_enabled(enabled);
    }
    if let Some(tray) = app.tray_by_id("tray") {
        let _ = tray.set_tooltip(Some(if version.is_some() {
            format!("WT Companion: update {v} ready")
        } else {
            "WT Companion: click for the dashboard".into()
        }));
    }
}

async fn check_update(app: &AppHandle) -> Option<Update> {
    if UPDATING.load(Ordering::SeqCst) {
        return None;
    }
    // One that already waits for its button stays on show meanwhile.
    if app.state::<AppState>().engine.update().version.is_none() {
        set_update(app, Step::Checking, None, false);
    }
    let found = match app.updater() {
        Ok(u) => u.check().await,
        Err(e) => Err(e),
    };
    match found {
        Ok(Some(u)) => {
            tracing::info!("update {} available (running {})", u.version, u.current_version);
            set_update(app, Step::Available, Some(&u.version), false);
            Some(u)
        }
        Ok(None) => {
            set_update(app, Step::Current, None, false);
            None
        }
        Err(e) => {
            tracing::warn!("update check: {e}");
            set_update(app, Step::Failed, None, false);
            None
        }
    }
}

/// Download the update in the background, wait for a moment that disturbs nobody
/// and install it. Clicking an update button meanwhile installs it at once.
async fn auto_update(app: &AppHandle, engine: &Engine, u: Update) {
    let version = u.version.clone();
    if Tried::load(&app_dir()).is_some_and(|t| t.version == version) {
        tracing::warn!("update {version} didn't install last time; leaving it to the update button");
        return;
    }
    if UPDATING.swap(true, Ordering::SeqCst) {
        return;
    }
    INSTALL_NOW.store(false, Ordering::SeqCst);
    set_update(app, Step::Downloading, Some(&version), true);
    let got = u.download(|_, _| {}, || {}).await;
    UPDATING.store(false, Ordering::SeqCst);
    match got {
        Ok(bytes) => *READY.lock().unwrap_or_else(PoisonError::into_inner) = Some((u, bytes)),
        Err(e) => {
            tracing::warn!("update download: {e}");
            set_update(app, Step::Failed, Some(&version), true);
            return;
        }
    }
    set_update(app, Step::Ready, Some(&version), true);
    tracing::info!("update {version} downloaded; installing it when nothing is going on");
    let dashboard = || app.get_webview_window("main");
    let mut closed_since: Option<Instant> = None;
    loop {
        // Installed by hand meanwhile, or the setting was turned off.
        if READY.lock().unwrap_or_else(PoisonError::into_inner).is_none() || !engine.config().auto_update {
            return;
        }
        if INSTALL_NOW.swap(false, Ordering::SeqCst) {
            break;
        }
        if let Some(m) = Moment::from_snapshot(&engine.snapshot_json()) {
            closed_since = if m.connected { None } else { closed_since.or_else(|| Some(Instant::now())) };
            // In front is not in use: left like that, the app would never update.
            let using_dashboard = since_opened() > JUST_OPENED
                && untouched() < AWAY
                && dashboard().is_some_and(|w| w.is_focused().unwrap_or(false));
            let busy = engine.overlay_edit() || engine.test_mode() || using_dashboard;
            if may_install(m, busy, since_opened(), closed_since.map(|t| t.elapsed()).unwrap_or_default()) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    if UPDATING.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some((u, bytes)) = take_ready() else {
        UPDATING.store(false, Ordering::SeqCst);
        return;
    };
    let dashboard_open = dashboard().is_some_and(|w| w.is_visible().unwrap_or(false));
    if let Err(e) = (Tried { version: version.clone(), dashboard_open }).save(&app_dir()) {
        // Without the note a broken update could install again on every start.
        tracing::warn!("automatic update skipped, can't write the data folder: {e}");
        UPDATING.store(false, Ordering::SeqCst);
        set_update(app, Step::Available, Some(&version), false);
        return;
    }
    run_installer(app, u, bytes).await;
}

/// Install now: the update that is already downloaded, or download it first.
async fn install_update(app: AppHandle) {
    if UPDATING.load(Ordering::SeqCst) {
        // Being downloaded already: install it as soon as it is here.
        INSTALL_NOW.store(true, Ordering::SeqCst);
        return;
    }
    let (u, bytes) = match take_ready() {
        Some((u, bytes)) => {
            if UPDATING.swap(true, Ordering::SeqCst) {
                return;
            }
            (u, bytes)
        }
        None => {
            let Some(u) = check_update(&app).await else { return };
            if UPDATING.swap(true, Ordering::SeqCst) {
                return;
            }
            set_update(&app, Step::Downloading, Some(&u.version), true);
            match u.download(|_, _| {}, || {}).await {
                Ok(bytes) => (u, bytes),
                Err(e) => {
                    tracing::warn!("update download: {e}");
                    UPDATING.store(false, Ordering::SeqCst);
                    set_update(&app, Step::Failed, Some(&u.version), false);
                    return;
                }
            }
        }
    };
    // Come back with the dashboard as it is now, like after an automatic update.
    let dashboard_open = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false));
    let _ = (Tried { version: u.version.clone(), dashboard_open }).save(&app_dir());
    run_installer(&app, u, bytes).await;
}

/// Hand over to the update's installer, which closes this copy and starts the
/// new one. Call with `UPDATING` set.
async fn run_installer(app: &AppHandle, u: Update, bytes: Vec<u8>) {
    tracing::info!("installing update {}", u.version);
    set_update(app, Step::Installing, Some(&u.version), true);
    // Long enough to read on the dashboard why the window is about to close.
    if app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    QUITTING.store(true, Ordering::SeqCst);
    for w in app.webview_windows().values() {
        if w.label() != "overlay" {
            save_placement(w);
        }
    }
    if let Err(e) = u.install(bytes) {
        tracing::warn!("update install: {e}");
        QUITTING.store(false, Ordering::SeqCst);
        UPDATING.store(false, Ordering::SeqCst);
        set_update(app, Step::Failed, Some(&u.version), false);
        return;
    }
    app.restart();
}

/// Hide or show the overlay from anywhere, even mid-battle.
const OVERLAY_HOTKEY: &str = "Ctrl+Shift+O";

fn overlay_hotkey() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyO)
}

fn toggle_overlay(app: &AppHandle) {
    let item = app.try_state::<ToggleItem>();
    let label = |t: &str| {
        if let Some(i) = &item {
            let _ = i.0.set_text(format!("{t} overlay ({OVERLAY_HOTKEY})"));
        }
    };
    match overlay(app) {
        Some(w) if w.is_visible().unwrap_or(false) => {
            let _ = w.hide();
            label("Show");
        }
        Some(w) => {
            let _ = w.show();
            label("Hide");
        }
        None => {
            if create_overlay(app).is_ok() {
                label("Hide");
            }
        }
    }
}

// ---------- start with Windows ----------

#[cfg(windows)]
fn set_autostart(on: bool) -> std::io::Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let (run, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    if on {
        let exe = std::env::current_exe()?;
        run.set_value("WT Companion", &format!("\"{}\" --minimized", exe.display()))
    } else {
        match run.delete_value("WT Companion") {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
}

#[cfg(not(windows))]
fn set_autostart(_on: bool) -> std::io::Result<()> {
    Ok(())
}

/// Keep the Windows sign-in entry in step with the setting. At start it is only
/// refreshed when on (so the path follows the app if it moved); it is removed only
/// when the user turns the setting off while the app runs. Runs with a separate
/// data folder (tests, replays) never touch it.
fn watch_autostart(engine: Engine) {
    if std::env::var_os("WTC_DATA_DIR").is_some() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut applied = engine.config().start_with_windows;
        if applied {
            if let Err(e) = set_autostart(true) {
                tracing::warn!("start with Windows: {e}");
            }
        }
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let want = engine.config().start_with_windows;
            if want != applied {
                match set_autostart(want) {
                    Ok(()) => tracing::info!("start with Windows: {}", if want { "on" } else { "off" }),
                    Err(e) => tracing::warn!("start with Windows: {e}"),
                }
                applied = want;
            }
        }
    });
}

/// Set when the user chose Quit, so closing windows doesn't bring them back.
static QUITTING: AtomicBool = AtomicBool::new(false);

fn url(port: u16, page: &str) -> tauri::Url {
    format!("http://127.0.0.1:{port}/{page}").parse().expect("valid url")
}

// ---------- single instance ----------

/// One plain HTTP request to the local server; the raw response, or None if
/// nothing listens. No runtime is needed this early.
fn local_request(port: u16, method: &str, path: &str) -> Option<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(2000)));
    let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).ok()?;
    let mut buf = String::new();
    let _ = s.read_to_string(&mut buf);
    Some(buf)
}

/// If a WT Companion already serves `port`, ask it to show its dashboard and
/// return true.
fn hand_over_to_running(port: u16) -> bool {
    local_request(port, "POST", "/api/app/show").is_some_and(|r| r.starts_with("HTTP/1.1 200") && r.contains("wt-companion"))
}

/// An older WT Companion (before single-instance support) holds `port`: it has no
/// /api/app/show, but its /api/info answers with its data folder.
fn older_copy_running(port: u16) -> bool {
    local_request(port, "POST", "/api/app/show").is_some_and(|r| r.starts_with("HTTP/1.1 404") || r.starts_with("HTTP/1.1 405"))
        && local_request(port, "GET", "/api/info").is_some_and(|r| r.starts_with("HTTP/1.1 200") && r.contains("\"data_dir\""))
}

#[cfg(windows)]
fn message_box(title: &str, text: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (t, c) = (wide(text), wide(title));
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call;
    // a null owner window is allowed. 0x40 = MB_ICONINFORMATION.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x40);
    }
}

#[cfg(not(windows))]
fn message_box(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

// ---------- window placement (the dashboard lives on a second monitor) ----------

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Placement {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    maximized: bool,
}

fn placement_path(label: &str) -> std::path::PathBuf {
    app_dir().join(format!("window-{label}.json"))
}

fn load_placement(label: &str) -> Option<Placement> {
    serde_json::from_str(&std::fs::read_to_string(placement_path(label)).ok()?).ok()
}

/// Remember where a window is, unless it is minimised (its position is junk then).
fn save_placement(w: &WebviewWindow) {
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let p = if maximized {
        // Keep the restored size from before; just remember the monitor.
        let pos = w.outer_position().ok();
        load_placement(w.label())
            .map(|old| Placement { maximized: true, x: pos.map_or(old.x, |p| p.x), y: pos.map_or(old.y, |p| p.y), ..old })
    } else {
        match (w.outer_position(), w.inner_size()) {
            (Ok(pos), Ok(size)) => Some(Placement { x: pos.x, y: pos.y, w: size.width, h: size.height, maximized: false }),
            _ => None,
        }
    };
    if let Some(p) = p {
        let _ = std::fs::create_dir_all(app_dir());
        let _ = std::fs::write(placement_path(w.label()), serde_json::to_string(&p).unwrap_or_default());
    }
}

/// Put a window back where it was, if that spot is still on a connected monitor.
fn restore_placement(w: &WebviewWindow) {
    let Some(p) = load_placement(w.label()) else { return };
    let on_screen = w.available_monitors().unwrap_or_default().iter().any(|m| {
        let (mp, ms) = (m.position(), m.size());
        let (cx, cy) = (p.x + 60, p.y + 20); // a point on the title bar
        cx >= mp.x && cx < mp.x + ms.width as i32 && cy >= mp.y && cy < mp.y + ms.height as i32
    });
    if !on_screen {
        return;
    }
    let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
    if p.w >= 400 && p.h >= 300 {
        let _ = w.set_size(PhysicalSize::new(p.w, p.h));
    }
    if p.maximized {
        let _ = w.maximize();
    }
}

/// Open (or bring back) a regular window showing one of the server's pages.
fn open_page(app: &AppHandle, label: &str, page: &str, title: &str, size: (f64, f64), min: (f64, f64)) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let port = app.state::<AppState>().port;
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url(port, page)))
        .title(title)
        .inner_size(size.0, size.1)
        .min_inner_size(min.0, min.1)
        .visible(false)
        .build();
    match built {
        Ok(w) => {
            restore_placement(&w);
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => tracing::warn!("{label} window: {e}"),
    }
}

fn open_dashboard(app: &AppHandle) {
    open_page(app, "main", "", "WT Companion", (1320.0, 900.0), (760.0, 520.0));
}

// ---------- map guide ----------

/// WarDevOps' page for a map, in a window of its own, whole and as its owner made
/// it. Anything that leads away from that site goes to the normal browser.
fn open_guide(app: &AppHandle, page: &str) {
    let Ok(target) = page.parse::<tauri::Url>() else { return };
    if let Some(w) = app.get_webview_window("guide") {
        // Already on that map: keep the side and the pictures you had open.
        if w.url().map_or(true, |now| now.path() != target.path()) {
            let _ = w.navigate(target);
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let outside = |url: &tauri::Url| {
        if matches!(url.scheme(), "http" | "https") {
            if let Err(e) = wt_server::open_in_browser(url.as_str()) {
                tracing::warn!("open {url}: {e}");
            }
        }
    };
    let built = WebviewWindowBuilder::new(app, "guide", WebviewUrl::External(target))
        .title("WarDevOps map guide")
        // Under 760 px the site switches to its phone layout: tap a tank, no hover.
        .inner_size(1240.0, 940.0)
        .min_inner_size(360.0, 420.0)
        .visible(false)
        .on_navigation(move |url| {
            let stays = wt_core::guide::is_page(url.as_str());
            if !stays {
                outside(url);
            }
            stays
        })
        .on_new_window(move |url, _| {
            outside(&url);
            NewWindowResponse::Deny
        })
        .build();
    match built {
        Ok(w) => {
            restore_placement(&w);
            let _ = w.show();
            let _ = w.set_focus();
        }
        Err(e) => tracing::warn!("guide window: {e}"),
    }
}

// ---------- overlay ----------

fn overlay(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("overlay")
}

fn create_overlay(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let port = app.state::<AppState>().port;
    let w = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::External(url(port, "overlay")))
        .title("WT Companion overlay")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()?;
    // Cover the monitor the game is most likely on (the primary one).
    if let Ok(Some(m)) = w.primary_monitor() {
        let _ = w.set_position(*m.position());
        let _ = w.set_size(*m.size());
    }
    // Show before making it click-through: the native window must exist first.
    w.show()?;
    w.set_ignore_cursor_events(true)?;
    Ok(w)
}

fn set_edit_mode(app: &AppHandle, on: bool, edit_item: &MenuItem<tauri::Wry>) {
    let engine = &app.state::<AppState>().engine;
    engine.set_overlay_edit(on);
    if let Some(w) = overlay(app) {
        let _ = w.set_ignore_cursor_events(!on);
        if on {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
    let _ = edit_item.set_text(if on { "Lock overlay" } else { "Move overlay widgets…" });
}

fn main() {
    wt_server::logging::init("WT Companion");
    let cfg = Config::load_or_default();
    if hand_over_to_running(cfg.server_port) {
        tracing::info!("already running: showed the existing dashboard instead");
        return;
    }
    if older_copy_running(cfg.server_port) {
        // Running both would record every battle twice.
        tracing::warn!("an older WT Companion holds port {}; asking the user to quit it", cfg.server_port);
        message_box(
            "WT Companion",
            "An older version of WT Companion is still running.\n\nQuit it from its tray icon (right-click the icon, then Quit; there may be more than one), then start WT Companion again.",
        );
        return;
    }
    let start_hidden = std::env::args().any(|a| a == "--minimized");
    let force_dashboard = std::env::args().any(|a| a == "--dashboard");
    // Fresh from an automatic update: come back the way it was, without a window
    // popping up if the dashboard was closed.
    let updated = Tried::finished(&app_dir(), env!("CARGO_PKG_VERSION"));
    if let Some(t) = &updated {
        tracing::info!("updated by itself to {}", t.version);
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed && *shortcut == overlay_hotkey() {
                        toggle_overlay(app);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let cfg = Config::load_or_default();
            let needs_setup = cfg.player_name.trim().is_empty();
            let running = tauri::async_runtime::block_on(async {
                match wt_server::start(cfg.clone()).await {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        // Another copy starting at the same moment (double-click)?
                        // Give it a moment to answer, then hand over to it.
                        for _ in 0..10 {
                            if hand_over_to_running(cfg.server_port) {
                                tracing::info!("another copy took port {}; handing over", cfg.server_port);
                                std::process::exit(0);
                            }
                            tokio::time::sleep(Duration::from_millis(300)).await;
                        }
                        // Some other program owns the port: use any free one.
                        tracing::warn!("port {} unavailable ({e}), using a random port", cfg.server_port);
                        let mut c = cfg.clone();
                        c.server_port = 0;
                        wt_server::start(c).await
                    }
                }
            })?;
            app.manage(AppState { engine: running.engine.clone(), port: running.port });

            // A second launch asks us (through the server) to show the dashboard.
            {
                let handle = app.handle().clone();
                let engine = running.engine.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        engine.show_dashboard.notified().await;
                        let h = handle.clone();
                        let _ = handle.run_on_main_thread(move || opened(&h));
                    }
                });
            }

            // The dashboard asks for a map's page in the guide window.
            {
                let handle = app.handle().clone();
                let mut page = running.engine.guide_page.subscribe();
                tauri::async_runtime::spawn(async move {
                    while page.changed().await.is_ok() {
                        let Some(url) = page.borrow_and_update().clone() else { continue };
                        let h = handle.clone();
                        let _ = handle.run_on_main_thread(move || open_guide(&h, &url));
                    }
                });
            }

            let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
            let gauges = MenuItem::with_id(app, "gauges", "Open gauges window", true, None::<&str>)?;
            let map = MenuItem::with_id(app, "map", "Open map window", true, None::<&str>)?;
            let toggle = MenuItem::with_id(app, "toggle", format!("Hide overlay ({OVERLAY_HOTKEY})"), true, None::<&str>)?;
            app.manage(ToggleItem(toggle.clone()));
            if let Err(e) = app.global_shortcut().register(overlay_hotkey()) {
                tracing::warn!("hotkey {OVERLAY_HOTKEY} unavailable: {e}");
            }
            watch_autostart(running.engine.clone());
            let edit = MenuItem::with_id(app, "edit", "Move overlay widgets…", true, None::<&str>)?;
            let update = MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
            app.manage(UpdateItem(update.clone()));
            let quit = MenuItem::with_id(app, "quit", "Quit WT Companion", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &gauges, &map, &sep, &toggle, &edit, &sep2, &update, &quit])?;

            let edit_c = edit.clone();
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip("WT Companion: click for the dashboard")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } =
                        event
                    {
                        opened(tray.app_handle());
                    }
                })
                .on_menu_event(move |app, ev| match ev.id().as_ref() {
                    "open" => opened(app),
                    "gauges" => open_page(app, "gauges", "gauges", "WT Companion gauges", (900.0, 560.0), (360.0, 280.0)),
                    "map" => open_page(app, "map", "map", "WT Companion map", (720.0, 820.0), (320.0, 360.0)),
                    "toggle" => toggle_overlay(app),
                    "update" => {
                        let engine = &app.state::<AppState>().engine;
                        if engine.update().version.is_some() {
                            engine.install_update.notify_one();
                        } else {
                            engine.check_update.notify_one();
                        }
                    }
                    "edit" => {
                        let on = !app.state::<AppState>().engine.overlay_edit();
                        set_edit_mode(app, on, &edit_c);
                    }
                    "quit" => {
                        QUITTING.store(true, Ordering::SeqCst);
                        for w in app.webview_windows().values() {
                            if w.label() != "overlay" {
                                save_placement(w);
                            }
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            start_update_checks(app.handle().clone(), running.engine.clone());
            if let Err(e) = create_overlay(app.handle()) {
                tracing::warn!("overlay window: {e}");
            }
            // Show the dashboard on start (so launching it visibly does something),
            // unless turned off or started with --minimized (e.g. from autostart).
            let show = match &updated {
                Some(t) => t.dashboard_open,
                None => force_dashboard || (cfg.open_dashboard_on_start && !start_hidden),
            };
            if needs_setup || show {
                open_dashboard(app.handle());
            }
            tracing::info!("WT Companion on port {}", running.port);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // Closing a regular window keeps the app running in the tray.
            WindowEvent::CloseRequested { api, .. } if window.label() != "overlay" => {
                if let Some(w) = window.app_handle().get_webview_window(window.label()) {
                    save_placement(&w);
                }
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            // Remember placement when the user is done moving (focus leaves the window).
            WindowEvent::Focused(false) if window.label() != "overlay" => {
                if let Some(w) = window.app_handle().get_webview_window(window.label()) {
                    save_placement(&w);
                }
            }
            // The overlay must never silently disappear: if its window is destroyed
            // (other than on Quit), build it again.
            WindowEvent::Destroyed if window.label() == "overlay" && !QUITTING.load(Ordering::SeqCst) => {
                tracing::warn!("overlay window was destroyed; recreating it");
                let app = window.app_handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1500));
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if overlay(&a).is_none() {
                            if let Err(e) = create_overlay(&a) {
                                tracing::warn!("overlay window: {e}");
                            }
                        }
                    });
                });
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building WT Companion");

    app.run(|_app, event| match event {
        // Lives in the tray: the last window closing is not a reason to quit.
        // Only Quit (an explicit exit code) ends the app.
        RunEvent::ExitRequested { code: None, api, .. } if !QUITTING.load(Ordering::SeqCst) => {
            tracing::info!("all windows closed; staying in the tray");
            api.prevent_exit();
        }
        RunEvent::Exit => tracing::info!("WT Companion exiting"),
        _ => {}
    });
}

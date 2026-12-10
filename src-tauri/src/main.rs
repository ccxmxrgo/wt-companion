// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! WT Companion desktop app: runs the engine + local server, opens the
//! dashboard, and shows a transparent, click-through overlay on top of the game
//! (run War Thunder in borderless/windowed mode). Lives in the system tray.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tracing_subscriber::EnvFilter;
use wt_core::config::Config;
use wt_core::Engine;

struct AppState {
    engine: Engine,
    port: u16,
}

fn url(port: u16, page: &str) -> tauri::Url {
    format!("http://127.0.0.1:{port}/{page}").parse().expect("valid url")
}

fn open_dashboard(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let port = app.state::<AppState>().port;
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url(port, "")))
        .title("WT Companion")
        .inner_size(1320.0, 900.0)
        .min_inner_size(760.0, 520.0)
        .build();
}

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
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let cfg = Config::load_or_default();
            let needs_setup = cfg.player_name.trim().is_empty();
            let running = tauri::async_runtime::block_on(async {
                match wt_server::start(cfg.clone()).await {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        // Port taken (another copy running?) — fall back to any free port.
                        tracing::warn!("port {} unavailable ({e}), using a random port", cfg.server_port);
                        let mut c = cfg.clone();
                        c.server_port = 0;
                        wt_server::start(c).await
                    }
                }
            })?;
            app.manage(AppState { engine: running.engine.clone(), port: running.port });

            let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
            let toggle = MenuItem::with_id(app, "toggle", "Hide overlay", true, None::<&str>)?;
            let edit = MenuItem::with_id(app, "edit", "Move overlay widgets…", true, None::<&str>)?;
            let map = MenuItem::with_id(app, "map", "Open phone map here", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&open, &toggle, &edit, &map, &sep, &quit])?;

            let (toggle_c, edit_c) = (toggle.clone(), edit.clone());
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip("WT Companion")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::DoubleClick { .. } = event {
                        open_dashboard(tray.app_handle());
                    }
                })
                .on_menu_event(move |app, ev| match ev.id().as_ref() {
                    "open" => open_dashboard(app),
                    "toggle" => match overlay(app) {
                        Some(w) if w.is_visible().unwrap_or(false) => {
                            let _ = w.hide();
                            let _ = toggle_c.set_text("Show overlay");
                        }
                        Some(w) => {
                            let _ = w.show();
                            let _ = toggle_c.set_text("Hide overlay");
                        }
                        None => {
                            if create_overlay(app).is_ok() {
                                let _ = toggle_c.set_text("Hide overlay");
                            }
                        }
                    },
                    "edit" => {
                        let on = !app.state::<AppState>().engine.overlay_edit();
                        set_edit_mode(app, on, &edit_c);
                    }
                    "map" => {
                        let port = app.state::<AppState>().port;
                        let _ = WebviewWindowBuilder::new(app, "map", WebviewUrl::External(url(port, "map")))
                            .title("WT Companion map")
                            .inner_size(720.0, 820.0)
                            .build();
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            if let Err(e) = create_overlay(app.handle()) {
                tracing::warn!("overlay window: {e}");
            }
            // Open the dashboard until a nickname is set, so setup is obvious.
            if needs_setup || std::env::args().any(|a| a == "--dashboard") {
                open_dashboard(app.handle());
            }
            tracing::info!("WT Companion on port {}", running.port);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the dashboard keeps the app running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running WT Companion");
}

//! HTTP server: serves the UI pages and a small JSON API over the engine.
//!
//! Read-only endpoints (snapshot, stream, map, stats) are open to the LAN so a
//! phone or tablet can show the map and gauges. Anything that changes settings or
//! reveals secrets (Discord webhook, API keys) only answers to this PC.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use anyhow::Result;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::Stream;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use wt_core::config::{app_dir, Config};
use wt_core::integrations::{post_discord, MatchSummary};
use wt_core::recorder::Recorder;
use wt_core::update::Step;
use wt_core::{guide, Engine, Shared};

pub mod logging;

#[derive(RustEmbed)]
#[folder = "../../ui/dist"]
struct Assets;

pub struct Running {
    pub engine: Engine,
    pub port: u16,
    pub lan_ip: Option<IpAddr>,
}

impl Running {
    pub fn local_url(&self, page: &str) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, page.trim_start_matches('/'))
    }
}

/// Start the engine and the web server on the current tokio runtime.
pub async fn start(config: Config) -> Result<Running> {
    let port = config.server_port;
    let lan = config.lan_access;
    // Bind first: if another copy owns the port we must fail before touching the
    // recorder, whose startup closes "unfinished" matches (the other copy's live one).
    let bind: IpAddr = if lan { [0, 0, 0, 0].into() } else { [127, 0, 0, 1].into() };
    let listener = tokio::net::TcpListener::bind((bind, port)).await?;
    let port = listener.local_addr()?.port();
    let rec = Recorder::open(&app_dir().join("recorder.sqlite"))?;
    let engine = Shared::new(config, rec);
    // Supervise the engine: if a tick ever panics (the panic is logged by
    // `logging::init`), start a fresh loop instead of freezing the app.
    let e = engine.clone();
    tokio::spawn(async move {
        loop {
            match tokio::spawn(wt_core::run(e.clone())).await {
                Err(err) if err.is_panic() => {
                    tracing::error!("engine loop crashed, restarting it");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                _ => break,
            }
        }
    });

    let app = router(engine.clone());
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await {
            tracing::error!("server: {e}");
        }
    });
    Ok(Running { engine, port, lan_ip: if lan { lan_ip() } else { None } })
}

/// Best-effort LAN address (no packets are sent).
pub fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

pub fn router(engine: Engine) -> Router {
    let private = Router::new()
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/test-mode", post(set_test_mode))
        .route("/api/overlay-edit", post(set_overlay_edit))
        .route("/api/app/show", post(show_app))
        .route("/api/app/update", post(install_update))
        .route("/api/app/check-update", post(check_update))
        .route("/api/open-url", post(open_url))
        .route("/api/brdb/refresh", post(refresh_brdb))
        .route("/api/discord/test", post(discord_test))
        .route("/api/matches/:id/delete", post(delete_match))
        .route("/api/matches/:id/result", post(set_result))
        .route("/api/lineup", post(say_lineup))
        .route("/api/maps/:key/describe", post(describe_map))
        .route("/api/captures", get(captures))
        .route("/api/captures/delete", post(delete_captures))
        .route_layer(middleware::from_fn(local_only));

    Router::new()
        .route("/api/snapshot", get(snapshot))
        .route("/api/stream", get(stream))
        .route("/api/info", get(info))
        .route("/api/stats", get(stats))
        .route("/api/nations", get(nations))
        .route("/api/matches", get(matches))
        .route("/api/matches/:id", get(match_detail))
        .route("/api/matches/:id/notes", get(match_notes))
        .route("/api/progress", get(progress))
        .route("/api/perf", get(perf))
        .route("/api/maps", get(maps))
        .route("/api/maps/:key", get(map_heat))
        .route("/api/maps/:key/img", get(saved_map_img))
        .route("/map.img", get(map_img))
        .route("/api/route", post(set_route).route_layer(middleware::from_fn(same_site)))
        .merge(private)
        .fallback(static_file)
        .with_state(engine)
}

async fn local_only(ConnectInfo(addr): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    if !addr.ip().is_loopback() {
        (StatusCode::FORBIDDEN, "settings can only be changed on the PC running WT Companion").into_response()
    } else if !own_page(req.headers()) {
        (StatusCode::FORBIDDEN, "only WT Companion's own pages can do this").into_response()
    } else {
        next.run(req).await
    }
}

/// A web page open in the browser of this PC also reaches us from this PC. The
/// browser says which page is asking (`Origin`) and under which name it looked us
/// up (`Host`): both have to be this PC, or any site could delete your battles.
fn own_page(headers: &HeaderMap) -> bool {
    let local = |authority: &str| {
        let host = match authority.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
            _ => authority,
        };
        matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    };
    let text = |name: header::HeaderName| headers.get(name).map(|v| v.to_str().unwrap_or("?"));
    text(header::HOST).is_none_or(local) && text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(local))
}

/// For what a phone may do too: no page of another site can.
async fn same_site(req: Request, next: Next) -> Response {
    if own_site(req.headers()) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "only WT Companion's own pages can do this").into_response()
    }
}

fn own_site(headers: &HeaderMap) -> bool {
    let text = |name: header::HeaderName| headers.get(name).map(|v| v.to_str().unwrap_or("?"));
    text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(|o| Some(o) == text(header::HOST)))
}

type ApiResult = Result<Response, (StatusCode, String)>;

fn err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn snapshot(State(e): State<Engine>) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], e.snapshot_json().as_str().to_owned()).into_response()
}

async fn stream(State(e): State<Engine>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let first = e.snapshot_json();
    let rx = BroadcastStream::new(e.subscribe());
    let s = tokio_stream::once(Ok(first))
        .chain(rx)
        .filter_map(|m| m.ok())
        .map(|json: Arc<String>| Ok(Event::default().data(json.as_str())));
    Sse::new(s).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
}

/// Another launch of the desktop app asks this one to show its dashboard.
async fn show_app(State(e): State<Engine>) -> Json<Value> {
    e.show_dashboard.notify_one();
    Json(json!({ "app": "wt-companion" }))
}

/// The dashboard's "check for updates".
async fn check_update(State(e): State<Engine>) -> ApiResult {
    if e.update().step == Step::Off {
        return Err((StatusCode::CONFLICT, "only the desktop app updates itself".into()));
    }
    e.check_update.notify_one();
    Ok(Json(json!({ "ok": true })).into_response())
}

/// The dashboard's "update now" button. Only the desktop app installs
/// updates; headless mode has none to offer.
async fn install_update(State(e): State<Engine>) -> ApiResult {
    if e.update().version.is_none() {
        return Err((StatusCode::CONFLICT, "no update is waiting".into()));
    }
    e.install_update.notify_one();
    Ok(Json(json!({ "ok": true })).into_response())
}

/// Open a link in the user's normal browser (the app's windows are embedded
/// webviews), or in the desktop app's guide window. Only links to sites the app
/// itself links to are allowed.
async fn open_url(State(e): State<Engine>, Json(body): Json<Value>) -> Response {
    let Some(url) = body.get("url").and_then(Value::as_str) else { return StatusCode::BAD_REQUEST.into_response() };
    let guide = guide::is_page(url);
    let spots = url.starts_with(wt_core::thunderspots::SITE) && !url.chars().any(|c| c.is_whitespace() || c == '"');
    if !guide && !spots {
        return StatusCode::FORBIDDEN.into_response();
    }
    // The desktop app has a window for the map guide.
    if guide && e.guide_page.receiver_count() > 0 {
        e.guide_page.send_replace(Some(url.to_string()));
        return Json(json!({ "ok": true })).into_response();
    }
    match open_in_browser(url) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => {
            tracing::warn!("open {url}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Hand a web address to the user's normal browser.
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let program = "explorer.exe";
    #[cfg(not(windows))]
    let program = "xdg-open";
    std::process::Command::new(program).arg(url).spawn().map(|_| ())
}

async fn info(State(e): State<Engine>, ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Json<Value> {
    let cfg = e.config();
    let ip = if cfg.lan_access { lan_ip() } else { None };
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "port": cfg.server_port,
        "lan_url": ip.map(|ip| format!("http://{ip}:{}/", cfg.server_port)),
        "is_local": addr.ip().is_loopback(),
        "data_dir": app_dir(),
        "replay_dir": wt_core::replays::folders(&cfg.replay_dir).first().filter(|_| addr.ip().is_loopback()),
    }))
}

async fn get_config(State(e): State<Engine>) -> Json<Config> {
    Json(e.config())
}

async fn put_config(State(e): State<Engine>, Json(c): Json<Config>) -> ApiResult {
    e.set_config(c).map_err(err)?;
    // The replay folder may be another one now.
    tokio::task::spawn_blocking(move || e.read_replays());
    Ok(Json(json!({"ok": true})).into_response())
}

#[derive(Deserialize)]
struct On {
    on: bool,
}

async fn set_test_mode(State(e): State<Engine>, Json(b): Json<On>) -> Json<Value> {
    e.set_test_mode(b.on);
    Json(json!({"ok": true}))
}

async fn set_overlay_edit(State(e): State<Engine>, Json(b): Json<On>) -> Json<Value> {
    e.set_overlay_edit(b.on);
    Json(json!({"ok": true}))
}

async fn refresh_brdb(State(e): State<Engine>) -> ApiResult {
    let n = e.refresh_brdb().await.map_err(err)?;
    Ok(Json(json!({"ok": true, "vehicles": n})).into_response())
}

async fn discord_test(State(e): State<Engine>) -> ApiResult {
    let cfg = e.config();
    let mut dc = cfg.discord.clone();
    dc.enabled = true;
    let s = MatchSummary {
        player: if cfg.player_name.is_empty() { "Test pilot".into() } else { cfg.player_name.clone() },
        army: Some("air".into()),
        vehicles: vec![("P-51D-5".into(), Some(4.0))],
        duration_s: 754.0,
        kills: 3,
        deaths: 1,
        tier_label: "Uptier: at least +0.7 (match top ≥ 4.7) — test message".into(),
        killed_by: vec!["Kurt (Bf 109 G-6)".into()],
        victims: vec!["Ivan (Yak-3)".into(), "Sasha (La-7)".into(), "Hans (Bf 109 G-6)".into()],
    };
    post_discord(&dc, &s).await.map_err(err)?;
    Ok(Json(json!({"ok": true})).into_response())
}

async fn stats(State(e): State<Engine>) -> ApiResult {
    let s = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).stats().map_err(err)?;
    Ok(Json(s).into_response())
}

/// Your lineups and vehicles by nation, and whether to show the wiki's pictures of them.
async fn nations(State(e): State<Engine>) -> ApiResult {
    let battles = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).outings().map_err(err)?;
    let cfg = e.config();
    let db = e.brdb.read().unwrap_or_else(PoisonError::into_inner);
    let nations = wt_core::nations::nations(&battles, &db, cfg.mode);
    Ok(Json(json!({ "pictures": cfg.vehicle_pictures, "nations": nations })).into_response())
}

#[derive(Deserialize)]
struct Limit {
    limit: Option<i64>,
}

async fn matches(State(e): State<Engine>, Query(q): Query<Limit>) -> ApiResult {
    let m = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).matches(q.limit.unwrap_or(100)).map_err(err)?;
    Ok(Json(m).into_response())
}

async fn match_detail(State(e): State<Engine>, Path(id): Path<i64>) -> ApiResult {
    let r = e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
    let m = r.match_row(id).map_err(err)?.ok_or((StatusCode::NOT_FOUND, "no such match".into()))?;
    let samples = r.samples(id).map_err(err)?;
    let events = r.events(id).map_err(err)?;
    let maps = r.match_maps(id).map_err(err)?;
    Ok(Json(json!({"match": m, "samples": samples, "events": events, "maps": maps})).into_response())
}

/// What stands out in one battle, its medals and how it ended.
async fn match_notes(State(e): State<Engine>, Path(id): Path<i64>) -> ApiResult {
    let r = e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
    let m = r.match_row(id).map_err(err)?.ok_or((StatusCode::NOT_FOUND, "no such match".into()))?;
    let (notes, medals) = (r.debrief(id).map_err(err)?, r.match_medals(id).map_err(err)?);
    let cfg = e.config();
    let asking = m.open && cfg.replay_results && cfg.server_results;
    Ok(Json(json!({"result": m.result, "result_from": m.result_from, "asking": asking, "map_name": m.map_name, "notes": notes, "medals": medals})).into_response())
}

#[derive(Deserialize)]
struct Outcome {
    result: Option<String>,
}

/// Mark a battle won or lost; `null` takes the mark away.
async fn set_result(State(e): State<Engine>, Path(id): Path<i64>, Json(b): Json<Outcome>) -> ApiResult {
    let result = b.result.as_deref();
    if result.is_some_and(|r| r != "won" && r != "lost") {
        return Err((StatusCode::BAD_REQUEST, "won, lost or null".into()));
    }
    e.recorder.lock().unwrap_or_else(PoisonError::into_inner).set_result(id, result).map_err(err)?;
    Ok(Json(json!({"ok": true})).into_response())
}

#[derive(Deserialize)]
struct InLineup {
    key: String,
    counts: bool,
}

/// A vehicle is in your lineup of this battle, or isn't.
async fn say_lineup(State(e): State<Engine>, Json(b): Json<InLineup>) -> Json<Value> {
    e.say_lineup(&b.key, b.counts);
    Json(json!({"ok": true}))
}

#[derive(Deserialize)]
struct RouteTo {
    /// The map the place is on (`map.generation`).
    gen: i64,
    x: f64,
    y: f64,
}

/// Show the way to a place on the map, or with `null` stop showing it. A phone can do
/// this too: its map is where you tap.
async fn set_route(State(e): State<Engine>, Json(to): Json<Option<RouteTo>>) -> ApiResult {
    if to.as_ref().is_some_and(|t| !(0.0..=1.0).contains(&t.x) || !(0.0..=1.0).contains(&t.y)) {
        return Err((StatusCode::BAD_REQUEST, "not on the map".into()));
    }
    if !e.set_route(to.map(|t| (t.gen, [t.x, t.y]))) {
        return Err((StatusCode::CONFLICT, "the game shows another map now".into()));
    }
    Ok(Json(json!({"ok": true})).into_response())
}

async fn progress(State(e): State<Engine>) -> ApiResult {
    let p = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).progress().map_err(err)?;
    Ok(Json(p).into_response())
}

/// The raw captures kept for bug reports, which add up to gigabytes.
async fn captures(State(e): State<Engine>) -> Json<Value> {
    let (count, bytes) = wt_core::capture::usage(&wt_core::capture::captures_dir(), e.capture_dir().as_deref());
    Json(json!({ "count": count, "bytes": bytes }))
}

async fn delete_captures(State(e): State<Engine>) -> ApiResult {
    let n = wt_core::capture::clear(&wt_core::capture::captures_dir(), e.capture_dir().as_deref()).map_err(err)?;
    Ok(Json(json!({ "deleted": n })).into_response())
}

async fn maps(State(e): State<Engine>) -> ApiResult {
    let m = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).maps().map_err(err)?;
    Ok(Json(m).into_response())
}

#[derive(Deserialize)]
struct Before {
    before: Option<i64>,
}

#[derive(Deserialize)]
struct Description {
    name: Option<String>,
    /// A name the dashboard recognised by the map's picture.
    found: Option<String>,
    note: Option<String>,
}

/// Your own name or note for a map.
async fn describe_map(State(e): State<Engine>, Path(key): Path<String>, Json(d): Json<Description>) -> ApiResult {
    if !wt_core::maps::valid_key(&key) {
        return Err((StatusCode::BAD_REQUEST, "bad map key".into()));
    }
    let cut = |s: &String, n: usize| s.chars().take(n).collect::<String>();
    let (name, note) = (d.name.as_ref().map(|s| cut(s, 60)), d.note.as_ref().map(|s| cut(s, 2000)));
    let r = e.recorder.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = d.found.as_ref().map(|s| cut(s, 60)).filter(|s| !s.is_empty()) {
        r.found_name(&key, &found).map_err(err)?;
    }
    r.describe_map(&key, name.as_deref(), note.as_deref()).map_err(err)?;
    Ok(Json(json!({"ok": true})).into_response())
}

/// Your past on one map; `before` leaves out the battle on screen and later ones.
async fn map_heat(State(e): State<Engine>, Path(key): Path<String>, Query(q): Query<Before>) -> ApiResult {
    if !wt_core::maps::valid_key(&key) {
        return Err((StatusCode::BAD_REQUEST, "bad map key".into()));
    }
    let h = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).heat(&key, q.before).map_err(err)?;
    let h = h.ok_or((StatusCode::NOT_FOUND, "no such map".into()))?;
    Ok(Json(h).into_response())
}

/// A map picture saved during one of your battles (see `wt_core::maps`).
async fn saved_map_img(Path(key): Path<String>) -> ApiResult {
    let p = wt_core::maps::image_path(&key).ok_or((StatusCode::BAD_REQUEST, "bad map key".into()))?;
    let bytes = tokio::fs::read(&p).await.map_err(|_| (StatusCode::NOT_FOUND, "no saved picture".into()))?;
    Ok(([(header::CONTENT_TYPE, image_type(&bytes)), (header::CACHE_CONTROL, "no-cache")], bytes).into_response())
}

fn image_type(b: &[u8]) -> &'static str {
    if b.starts_with(b"<svg") || b.starts_with(b"<?xml") {
        "image/svg+xml"
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else {
        "image/jpeg"
    }
}

async fn delete_match(State(e): State<Engine>, Path(id): Path<i64>) -> ApiResult {
    e.recorder.lock().unwrap_or_else(PoisonError::into_inner).delete_match(id).map_err(err)?;
    Ok(Json(json!({"ok": true})).into_response())
}

async fn perf(State(e): State<Engine>) -> ApiResult {
    let p = e.recorder.lock().unwrap_or_else(PoisonError::into_inner).all_perf().map_err(err)?;
    Ok(Json(p).into_response())
}

#[derive(Deserialize)]
struct Gen {
    gen: Option<i64>,
}

async fn map_img(State(e): State<Engine>, Query(q): Query<Gen>) -> ApiResult {
    let bytes = e.map_image(q.gen).await.map_err(|x| (StatusCode::BAD_GATEWAY, x.to_string()))?;
    let ct = image_type(&bytes);
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "no-cache")], bytes.as_ref().clone()).into_response())
}

async fn static_file(uri: Uri) -> Response {
    let mut path = uri.path().trim_start_matches('/').to_string();
    if path.is_empty() {
        path = "index.html".into();
    }
    // Pretty URLs: /map -> map.html
    let candidates = [path.clone(), format!("{path}.html")];
    for p in candidates {
        if let Some(f) = Assets::get(&p) {
            let mime = mime_guess::from_path(&p).first_or_octet_stream();
            return ([(header::CONTENT_TYPE, mime.as_ref())], f.data.into_owned()).into_response();
        }
    }
    (StatusCode::NOT_FOUND, "not found").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_pages_may_change_things() {
        let asks = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            own_page(&h)
        };
        assert!(asks("127.0.0.1:8112", None));
        assert!(asks("127.0.0.1:8112", Some("http://127.0.0.1:8112")));
        assert!(asks("localhost:8112", Some("http://localhost:5173")));
        assert!(asks("[::1]:8112", Some("http://[::1]:8112")));
        assert!(!asks("127.0.0.1:8112", Some("https://example.com")));
        assert!(!asks("127.0.0.1:8112", Some("http://127.0.0.1.example.com")));
        assert!(!asks("127.0.0.1:8112", Some("null")));
        // A name that was pointed at this PC.
        assert!(!asks("example.com:8112", Some("http://example.com:8112")));
    }

    #[test]
    fn a_phone_may_set_the_route_but_no_other_site() {
        let asks = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            own_site(&h)
        };
        assert!(asks("192.168.1.20:8112", Some("http://192.168.1.20:8112")));
        assert!(asks("127.0.0.1:8112", None));
        assert!(!asks("127.0.0.1:8112", Some("https://example.com")));
        assert!(!asks("192.168.1.20:8112", Some("http://192.168.1.21:8112")));
        assert!(!asks("127.0.0.1:8112", Some("null")));
    }
}

//! `--replay <capture>`: serve a raw capture recorded by the app (Settings →
//! Raw capture) as if the game were running, so a real battle can be played
//! back through the whole app. Loops: the battle, then a short hangar break.
//!
//! Plain endpoints return the latest recorded body at the current replay time.
//! `/hudmsg` and `/gamechat` are rebuilt from every message recorded so far and
//! filtered by the client's `lastEvt` / `lastDmg` / `lastId`, like the game does,
//! so the app's own polling cadence doesn't have to match the recording.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde_json::Value;
use wt_api::capture::{self, Entry};

/// Seconds of "hangar" served between loops, so the app ends the battle.
const HANGAR_GAP_S: f64 = 12.0;

const PLAIN: [&str; 5] = ["/state", "/indicators", "/map_info.json", "/map_obj.json", "/mission.json"];

pub struct Replay {
    t0: Instant,
    speed: f64,
    duration: f64,
    plain: HashMap<&'static str, Vec<(f64, String)>>,
    /// (first seen at, list "events"/"damage", message)
    hud: Vec<(f64, &'static str, Value)>,
    chat: Vec<(f64, Value)>,
    map_img: Option<Vec<u8>>,
}

impl Replay {
    pub fn load(path: &Path, speed: f64) -> anyhow::Result<Self> {
        let entries = capture::read(path)?;
        anyhow::ensure!(!entries.is_empty(), "no entries in {}", path.display());
        let dir = if path.is_dir() { path.to_path_buf() } else { path.parent().unwrap_or(Path::new(".")).to_path_buf() };
        let map_img = std::fs::read(dir.join(capture::MAP_IMAGE)).ok();
        let mut r = Self::from_entries(&entries, speed);
        r.map_img = map_img;
        Ok(r)
    }

    pub fn from_entries(entries: &[Entry], speed: f64) -> Self {
        let mut plain: HashMap<&'static str, Vec<(f64, String)>> = HashMap::new();
        let mut hud = vec![];
        let mut chat = vec![];
        let (mut seen_hud, mut seen_chat) = (HashSet::new(), HashSet::new());
        for e in entries {
            let ep = e.endpoint();
            if let Some(k) = PLAIN.iter().find(|k| **k == ep) {
                plain.entry(k).or_default().push((e.t, e.body.clone()));
            } else if ep == "/hudmsg" {
                let Ok(v) = serde_json::from_str::<Value>(&e.body) else { continue };
                for list in ["events", "damage"] {
                    for m in v.get(list).and_then(Value::as_array).into_iter().flatten() {
                        let id = m.get("id").and_then(Value::as_i64).unwrap_or_default();
                        if seen_hud.insert((list, id)) {
                            // The mission clock runs at replay speed too, so the
                            // companion sees the same clock offsets as in the game.
                            let mut m = m.clone();
                            if let Some(t) = m.get("time").and_then(Value::as_f64).filter(|_| speed > 0.0 && speed != 1.0) {
                                m["time"] = Value::from((t / speed).round() as i64);
                            }
                            hud.push((e.t, list, m));
                        }
                    }
                }
            } else if ep == "/gamechat" {
                let Ok(Value::Array(v)) = serde_json::from_str::<Value>(&e.body) else { continue };
                for m in v {
                    let id = m.get("id").and_then(Value::as_i64).unwrap_or_default();
                    if seen_chat.insert(id) {
                        chat.push((e.t, m));
                    }
                }
            }
        }
        let duration = entries.iter().map(|e| e.t).fold(0.0, f64::max);
        Self { t0: Instant::now(), speed, duration, plain, hud, chat, map_img: None }
    }

    /// Replay time, or `None` during the hangar break between loops.
    fn now(&self) -> Option<f64> {
        let t = (self.t0.elapsed().as_secs_f64() * self.speed) % (self.duration + HANGAR_GAP_S);
        (t <= self.duration).then_some(t)
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Latest recorded body of a plain endpoint at time `t`.
    pub fn body_at(&self, endpoint: &str, t: f64) -> Option<&str> {
        let v = self.plain.get(endpoint)?;
        let i = v.partition_point(|(at, _)| *at <= t);
        (i > 0).then(|| v[i - 1].1.as_str())
    }

    pub fn hud_at(&self, t: f64, last_evt: i64, last_dmg: i64) -> Value {
        let pick = |list: &str, after: i64| -> Vec<Value> {
            self.hud
                .iter()
                .filter(|(at, l, m)| *at <= t && *l == list && m.get("id").and_then(Value::as_i64).unwrap_or_default() > after)
                .map(|(_, _, m)| m.clone())
                .collect()
        };
        serde_json::json!({"events": pick("events", last_evt), "damage": pick("damage", last_dmg)})
    }

    pub fn chat_at(&self, t: f64, last_id: i64) -> Value {
        Value::Array(
            self.chat
                .iter()
                .filter(|(at, m)| *at <= t && m.get("id").and_then(Value::as_i64).unwrap_or_default() > last_id)
                .map(|(_, m)| m.clone())
                .collect(),
        )
    }
}

fn json(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn hangar(endpoint: &str) -> String {
    match endpoint {
        "/map_obj.json" => "[]".into(),
        "/mission.json" => r#"{"objectives":null,"status":"fail"}"#.into(),
        _ => r#"{"valid":false}"#.into(),
    }
}

fn plain_handler(endpoint: &'static str) -> impl Fn(State<Arc<Replay>>) -> std::future::Ready<Response> + Clone {
    move |State(r): State<Arc<Replay>>| {
        let body = r.now().and_then(|t| r.body_at(endpoint, t)).map(str::to_string).unwrap_or_else(|| hangar(endpoint));
        std::future::ready(json(body))
    }
}

async fn hudmsg(State(r): State<Arc<Replay>>, Query(q): Query<HashMap<String, i64>>) -> Response {
    let v = match r.now() {
        Some(t) => r.hud_at(t, q.get("lastEvt").copied().unwrap_or(0), q.get("lastDmg").copied().unwrap_or(0)),
        None => serde_json::json!({"events": [], "damage": []}),
    };
    json(v.to_string())
}

async fn gamechat(State(r): State<Arc<Replay>>, Query(q): Query<HashMap<String, i64>>) -> Response {
    let v = match r.now() {
        Some(t) => r.chat_at(t, q.get("lastId").copied().unwrap_or(0)),
        None => Value::Array(vec![]),
    };
    json(v.to_string())
}

async fn map_img(State(r): State<Arc<Replay>>) -> Response {
    match &r.map_img {
        Some(b) => b.clone().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub fn router(r: Arc<Replay>) -> Router {
    let mut router = Router::new();
    for ep in PLAIN {
        router = router.route(ep, get(plain_handler(ep)));
    }
    router
        .route("/hudmsg", get(hudmsg))
        .route("/gamechat", get(gamechat))
        .route("/map.img", get(map_img))
        .route("/", get(|| async { "wt-mock replaying a raw capture" }))
        .with_state(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(t: f64, path: &str, body: &str) -> Entry {
        Entry { t, path: path.into(), body: body.into() }
    }

    #[test]
    fn serves_latest_body_and_rebuilds_feeds() {
        let r = Replay::from_entries(
            &[
                e(0.0, "/state", r#"{"valid":true,"H, m":1}"#),
                e(1.0, "/hudmsg?lastEvt=0&lastDmg=0", r#"{"events":[],"damage":[{"id":5,"msg":"a"}]}"#),
                e(2.0, "/state", r#"{"valid":true,"H, m":2}"#),
                e(2.5, "/hudmsg?lastEvt=0&lastDmg=5", r#"{"events":[{"id":1,"msg":"e"}],"damage":[{"id":6,"msg":"b"}]}"#),
                e(3.0, "/gamechat?lastId=0", r#"[{"id":9,"msg":"hi"}]"#),
            ],
            1.0,
        );
        assert_eq!(r.duration(), 3.0);
        assert_eq!(r.body_at("/state", 1.5), Some(r#"{"valid":true,"H, m":1}"#));
        assert_eq!(r.body_at("/state", 2.0), Some(r#"{"valid":true,"H, m":2}"#));
        assert_eq!(r.body_at("/indicators", 2.0), None);
        // Everything up to t=3, client has seen nothing yet.
        let h = r.hud_at(3.0, 0, 0);
        assert_eq!(h["damage"].as_array().unwrap().len(), 2);
        assert_eq!(h["events"].as_array().unwrap().len(), 1);
        // Client already has damage id 5.
        assert_eq!(r.hud_at(3.0, 0, 5)["damage"].as_array().unwrap().len(), 1);
        // Not yet recorded at t=1.5.
        assert_eq!(r.hud_at(1.5, 0, 0)["damage"].as_array().unwrap().len(), 1);
        assert_eq!(r.chat_at(2.9, 0).as_array().unwrap().len(), 0);
        assert_eq!(r.chat_at(3.0, 0).as_array().unwrap().len(), 1);
    }
}

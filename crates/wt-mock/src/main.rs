//! Fake War Thunder telemetry server for developing without the game.
//!
//!   cargo run -p wt-mock -- [--port 8111] [--speed 1.0]
//!   cargo run -p wt-mock -- --replay <capture folder or raw.jsonl> [--speed 1.0]
//!
//! Loops forever: an air battle (P-51D-5, partial uptier), a hangar break,
//! a ground battle (Pz.IV H, full uptier), another hangar break. `--speed 5`
//! plays it five times faster.

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

mod replay;

const PLAYER: &str = "Carlos";
const BATTLE_S: f64 = 150.0;
const HANGAR_S: f64 = 25.0;

#[derive(Clone)]
struct App {
    t0: Instant,
    speed: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Air(f64),
    Ground(f64),
    Hangar,
}

impl App {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64() * self.speed
    }

    /// Phase and the number of completed cycles (for unique hudmsg ids).
    fn phase(&self) -> (Phase, u64) {
        let cycle = 2.0 * (BATTLE_S + HANGAR_S);
        let t = self.now();
        let n = (t / cycle) as u64;
        let t = t % cycle;
        let p = if t < BATTLE_S {
            Phase::Air(t)
        } else if t < BATTLE_S + HANGAR_S {
            Phase::Hangar
        } else if t < 2.0 * BATTLE_S + HANGAR_S {
            Phase::Ground(t - BATTLE_S - HANGAR_S)
        } else {
            Phase::Hangar
        };
        (p, n)
    }
}

const AIR_DEATH: f64 = 120.0;
const GROUND_DEATH: f64 = 130.0;

fn air_feed() -> Vec<(f64, String)> {
    vec![
        (15.0, "=GRMIO= Joao (Spitfire F Mk IX) shot down Hans (Bf 109 G-6)".into()),
        (28.0, "Ivan (Yak-3) set afire Mike (F4U-4)".into()),
        (31.0, "Ivan (Yak-3) shot down Mike (F4U-4)".into()),
        (50.0, format!("{PLAYER} (P-51D-5) shot down Ivan (Yak-3)")),
        (66.0, "Fritz (Bf 109 G-6) set afire =GRMIO= Joao (Spitfire F Mk IX)".into()),
        (72.0, "Sasha (La-7) shot down Tom (P-51D-5)".into()),
        (88.0, format!("{PLAYER} (P-51D-5) severely damaged Sasha (La-7)")),
        (95.0, format!("{PLAYER} (P-51D-5) shot down Sasha (La-7)")),
        (110.0, "Kurt (Bf 109 G-6) set afire Carlos (P-51D-5)".into()),
        (AIR_DEATH, "Kurt (Bf 109 G-6) shot down Carlos (P-51D-5)".into()),
        (135.0, "Tom (P-51D-5) has crashed.".into()),
    ]
}

fn ground_feed() -> Vec<(f64, String)> {
    vec![
        (20.0, "Bob (M4A1 (76) W) destroyed Max (Jagdpanzer IV)".into()),
        (34.0, format!("{PLAYER} (Pz.IV H) destroyed Jim (M24)")),
        (47.0, "Oleg (ISU-152) destroyed Uwe (Pz.IV H)".into()),
        (60.0, "Light tank destroyed".into()), // noise, ignored
        (75.0, "Ace (F4U-4) destroyed Ralf (Jagdpanzer IV)".into()), // plane in ground battle
        (100.0, format!("{PLAYER} (Pz.IV H) set afire Oleg (ISU-152)")),
        (GROUND_DEATH, format!("Bob (M4A1 (76) W) destroyed {PLAYER} (Pz.IV H)")),
    ]
}

fn chat_script() -> Vec<(f64, &'static str, &'static str, bool, &'static str)> {
    vec![
        (8.0, "Sasha", "все на B, быстро", true, "All"),
        (25.0, "=GRMIO= Joao", "vamos lá, pessoal! cuidado com os 109", false, "Team"),
        (60.0, "Tom", "need help near A", false, "Team"),
        (90.0, "Li", "小心左边", true, "All"),
    ]
}

async fn state(State(a): State<Arc<App>>) -> Json<Value> {
    match a.phase().0 {
        Phase::Air(t) if t < AIR_DEATH => {
            let wep = t < 60.0 || (100.0..118.0).contains(&t);
            let climb = if t < 60.0 { 15.0 } else if t < 70.0 { 3.0 } else { 0.5 };
            let alt = 100.0 + 15.0 * t.min(60.0) + 3.0 * (t - 60.0).clamp(0.0, 10.0) + 0.5 * (t - 70.0).max(0.0);
            let tas = 380.0 + if t < 60.0 { t * 0.5 } else { 30.0 + (t - 60.0) * 1.5 };
            let water = (70.0 + t * 0.75).min(114.0) - if t > 62.0 && t < 100.0 { (t - 62.0) * 0.4 } else { 0.0 };
            Json(json!({
                "valid": true,
                "aileron, %": 0, "elevator, %": 0, "rudder, %": 0,
                "flaps, %": 0, "gear, %": if t < 5.0 { 100 } else { 0 },
                "H, m": alt.round(),
                "TAS, km/h": tas.round(),
                "IAS, km/h": (tas * (1.0 - alt / 40000.0)).round(),
                "M": tas / 1200.0,
                "AoA, deg": 3.1, "AoS, deg": 0.0,
                "Ny": if (70.0..100.0).contains(&t) { 3.4 } else { 1.0 },
                "Vy, m/s": climb,
                "Wx, deg/s": 0,
                "Mfuel, kg": (330.0 - t * 0.15).max(0.0),
                "Mfuel0, kg": 330.0,
                "throttle 1, %": if wep { 110 } else { 100 },
                "RPM throttle 1, %": 100,
                "radiator 1, %": 60,
                "power 1, hp": if wep { 1720 } else { 1490 },
                "RPM 1": 3000,
                "manifold pressure 1, atm": if wep { 2.0 } else { 1.7 },
                "water temp 1, C": water.round(),
                "magneto 1": 3,
                "oil temp 1, C": (60.0 + t * 0.25).min(88.0).round(),
                "pitch 1, deg": 33,
                "thrust 1, kgs": 900,
                "efficiency 1, %": 82
            }))
        }
        _ => Json(json!({"valid": false})),
    }
}

async fn indicators(State(a): State<Arc<App>>) -> Json<Value> {
    match a.phase().0 {
        Phase::Air(t) if t < AIR_DEATH => {
            let compass = if (70.0..100.0).contains(&t) { (90.0 + (t - 70.0) * 18.0) % 360.0 } else { 90.0 };
            Json(json!({
                "valid": true, "army": "air", "type": "p-51d-5",
                "speed": 120.0, "compass": compass, "compass1": compass,
                "water_temperature": 90, "oil_temperature": 80,
                "throttle": 1.0, "gears": 0.0
            }))
        }
        Phase::Ground(t) if t < GROUND_DEATH => Json(json!({
            "valid": true, "army": "tank", "type": "tankModels/germ_pzkpfw_IV_ausf_H",
            "speed": if t % 40.0 < 25.0 { 28.0 } else { 0.0 },
            "gear": 4, "rpm": 2200, "driving_direction_mode": 0,
            "cruise_control": 0, "lws": 0, "ircm": 0,
            "stabilizer": 0, "gear_neutral": 0,
            "crew_total": 5, "crew_current": if t > 100.0 { 4 } else { 5 },
            "gunner_state": 0, "driver_state": 0
        })),
        _ => Json(json!({"valid": false})),
    }
}

async fn map_info(State(a): State<Arc<App>>) -> Json<Value> {
    let (p, n) = a.phase();
    match p {
        Phase::Hangar => Json(json!({"valid": false})),
        _ => Json(json!({
            "grid_steps": [8192.0, 8192.0],
            "grid_zero": [0.0, 65536.0],
            "grid_size": [65536.0, 65536.0],
            "hud_type": 0,
            "map_generation": n * 2 + if matches!(p, Phase::Ground(_)) { 1 } else { 0 },
            "map_max": [65536.0, 65536.0],
            "map_min": [0.0, 0.0],
            "valid": true
        })),
    }
}

async fn map_obj(State(a): State<Arc<App>>) -> Json<Value> {
    let blue = "#174DFF";
    let red = "#fa0C00";
    let squad = "#67F31F";
    let player = "#faC81E";
    match a.phase().0 {
        Phase::Air(t) => {
            let mut v = vec![
                json!({"type":"airfield","color":blue,"color[]":[23,77,255],"blink":0,"icon":"none","icon_bg":"none","sx":0.18,"sy":0.82,"ex":0.24,"ey":0.80}),
                json!({"type":"airfield","color":red,"color[]":[250,12,0],"blink":0,"icon":"none","icon_bg":"none","sx":0.78,"sy":0.18,"ex":0.84,"ey":0.16}),
                json!({"type":"aircraft","color":squad,"color[]":[103,243,31],"blink":0,"icon":"Fighter","icon_bg":"none","x":0.3 + t * 0.002,"y":0.7 - t * 0.002,"dx":0.7,"dy":-0.7}),
                json!({"type":"aircraft","color":blue,"color[]":[23,77,255],"blink":0,"icon":"Fighter","icon_bg":"none","x":0.35,"y":0.6 - t * 0.001,"dx":0.0,"dy":-1.0}),
                json!({"type":"aircraft","color":red,"color[]":[250,12,0],"blink":1,"icon":"Fighter","icon_bg":"none","x":0.6 - t * 0.001,"y":0.35,"dx":-1.0,"dy":0.0}),
                json!({"type":"ground_model","color":red,"color[]":[250,12,0],"blink":0,"icon":"Structure","icon_bg":"none","x":0.55,"y":0.5}),
            ];
            if t < AIR_DEATH {
                let ang = if (70.0..100.0).contains(&t) { (t - 70.0) * 0.3 } else { 0.0 };
                v.push(json!({"type":"aircraft","color":player,"color[]":[250,200,30],"blink":0,"icon":"Player","icon_bg":"none",
                    "x":0.22 + t * 0.0028,"y":0.80 - t * 0.0026,"dx":ang.cos(),"dy":-ang.sin()}));
            }
            Json(json!(v))
        }
        Phase::Ground(t) => {
            let mut v = vec![
                json!({"type":"capture_zone","color":"#FFFFFF","color[]":[255,255,255],"blink":0,"icon":"capture_zone","icon_bg":"none","x":0.5,"y":0.5}),
                json!({"type":"ground_model","color":blue,"color[]":[23,77,255],"blink":0,"icon":"MediumTank","icon_bg":"none","x":0.42,"y":0.62,"dx":0.0,"dy":-1.0}),
                json!({"type":"ground_model","color":red,"color[]":[250,12,0],"blink":0,"icon":"HeavyTank","icon_bg":"none","x":0.58,"y":0.4,"dx":0.0,"dy":1.0}),
                json!({"type":"respawn_base_tank","color":blue,"color[]":[23,77,255],"blink":0,"icon":"respawn_base_tank","icon_bg":"none","x":0.4,"y":0.8}),
            ];
            if t < GROUND_DEATH {
                v.push(json!({"type":"ground_model","color":player,"color[]":[250,200,30],"blink":0,"icon":"Player","icon_bg":"none",
                    "x":0.4 + t * 0.0008,"y":0.78 - t * 0.0018,"dx":0.3,"dy":-0.95}));
            }
            Json(json!(v))
        }
        Phase::Hangar => Json(json!([])),
    }
}

#[derive(Deserialize)]
struct HudQ {
    #[serde(rename = "lastEvt", default)]
    _last_evt: i64,
    #[serde(rename = "lastDmg", default)]
    last_dmg: i64,
}

async fn hudmsg(State(a): State<Arc<App>>, Query(q): Query<HudQ>) -> Json<Value> {
    let (p, n) = a.phase();
    let (t, feed, base) = match p {
        Phase::Air(t) => (t, air_feed(), n * 1000),
        Phase::Ground(t) => (t, ground_feed(), n * 1000 + 500),
        Phase::Hangar => return Json(json!({"events": [], "damage": []})),
    };
    let damage: Vec<Value> = feed
        .iter()
        .enumerate()
        .filter(|(_, (at, _))| *at <= t)
        .map(|(i, (at, msg))| (base as i64 + i as i64 + 1, at, msg))
        .filter(|(id, _, _)| *id > q.last_dmg)
        .map(|(id, at, msg)| json!({"id": id, "msg": msg, "sender": "", "enemy": false, "mode": "", "time": *at as i64}))
        .collect();
    Json(json!({"events": [], "damage": damage}))
}

#[derive(Deserialize)]
struct ChatQ {
    #[serde(rename = "lastId", default)]
    last_id: i64,
}

async fn gamechat(State(a): State<Arc<App>>, Query(q): Query<ChatQ>) -> Json<Value> {
    let (p, n) = a.phase();
    let t = match p {
        Phase::Air(t) | Phase::Ground(t) => t,
        Phase::Hangar => return Json(json!([])),
    };
    let base = (n * 100 + if matches!(p, Phase::Ground(_)) { 50 } else { 0 }) as i64;
    let v: Vec<Value> = chat_script()
        .into_iter()
        .enumerate()
        .filter(|(_, c)| c.0 <= t)
        .map(|(i, c)| (base + i as i64 + 1, c))
        .filter(|(id, _)| *id > q.last_id)
        .map(|(id, (at, sender, msg, enemy, mode))| json!({"id": id, "msg": msg, "sender": sender, "enemy": enemy, "mode": mode, "time": at as i64}))
        .collect();
    Json(json!(v))
}

async fn mission(State(a): State<Arc<App>>) -> Json<Value> {
    match a.phase().0 {
        Phase::Hangar => Json(json!({"objectives": null, "status": "fail"})),
        _ => Json(json!({"objectives": [{"primary": true, "status": "in_progress", "text": "Destroy enemy ground vehicles"}], "status": "running"})),
    }
}

/// A simple vector "map" so the phone map has something to draw on.
async fn map_img(State(a): State<Arc<App>>) -> impl IntoResponse {
    let ground = matches!(a.phase().0, Phase::Ground(_));
    let (bg, fg) = if ground { ("#4a5a3a", "#6b7d52") } else { ("#2f4f6f", "#4f7f5f") };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
<rect width="1024" height="1024" fill="{bg}"/>
<path d="M0 700 C200 600 300 800 520 680 S860 520 1024 600 L1024 1024 L0 1024Z" fill="{fg}"/>
<path d="M120 0 C220 200 160 400 300 520 S520 700 600 1024" stroke="#88aacc" stroke-width="14" fill="none"/>
<circle cx="700" cy="300" r="90" fill="{fg}"/>
<text x="20" y="40" fill="#ffffff88" font-family="sans-serif" font-size="28">wt-mock {}</text>
</svg>"##,
        if ground { "ground" } else { "air" }
    );
    ([(header::CONTENT_TYPE, "image/svg+xml")], svg)
}

async fn index() -> impl IntoResponse {
    "wt-mock: fake War Thunder telemetry. Endpoints: /state /indicators /map_info.json /map_obj.json /map.img /hudmsg /gamechat /mission.json"
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let port: u16 = arg("--port").and_then(|p| p.parse().ok()).unwrap_or(8111);
    let speed: f64 = arg("--speed").and_then(|p| p.parse().ok()).unwrap_or(1.0);
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("wt-mock [--port 8111] [--speed 1.0] [--replay <capture folder>]");
        return Ok(());
    }
    // Windows lets us bind 127.0.0.1 next to the game's 0.0.0.0, and the companion would
    // then record the fake battle as yours.
    if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
        anyhow::bail!("port {port} is in use (is War Thunder running?): pick another with --port");
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    if let Some(path) = arg("--replay") {
        let r = replay::Replay::load(std::path::Path::new(&path), speed)?;
        println!("wt-mock replaying {path} ({:.0} s, speed ×{speed}) on http://127.0.0.1:{port}", r.duration());
        axum::serve(listener, replay::router(Arc::new(r))).await?;
        return Ok(());
    }
    let app = Arc::new(App { t0: Instant::now(), speed });
    let router = Router::new()
        .route("/", get(index))
        .route("/state", get(state))
        .route("/indicators", get(indicators))
        .route("/map_info.json", get(map_info))
        .route("/map_obj.json", get(map_obj))
        .route("/map.img", get(map_img))
        .route("/hudmsg", get(hudmsg))
        .route("/gamechat", get(gamechat))
        .route("/mission.json", get(mission))
        .with_state(app);
    println!("wt-mock listening on http://127.0.0.1:{port} (speed ×{speed})");
    axum::serve(listener, router).await?;
    Ok(())
}

//! Typed client for the telemetry web server War Thunder runs on `127.0.0.1:8111`
//! while the game is open. Everything here is read-only: it only fetches the same
//! JSON the game's own browser map uses.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8111";

/// `/state` and `/indicators` both return flat JSON objects whose keys carry units
/// (e.g. `"H, m"`, `"TAS, km/h"`), and whose key set changes per vehicle. We keep
/// them as maps and expose typed accessors for the keys we use.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Flat(pub HashMap<String, Value>);

impl Flat {
    pub fn valid(&self) -> bool {
        self.0.get("valid").and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn num(&self, key: &str) -> Option<f64> {
        self.0.get(key).and_then(Value::as_f64)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }
    /// The highest value of a per-engine key over every engine the vehicle
    /// reports: `per_engine_max("water temp", "C")` reads "water temp 1, C",
    /// "water temp 2, C", … Twin- and four-engine planes number their engines.
    pub fn per_engine_max(&self, name: &str, unit: &str) -> Option<f64> {
        (1..=8).filter_map(|n| self.num(&format!("{name} {n}, {unit}"))).reduce(f64::max)
    }
    /// The lowest value of a per-engine key (see [`Self::per_engine_max`]).
    pub fn per_engine_min(&self, name: &str, unit: &str) -> Option<f64> {
        (1..=8).filter_map(|n| self.num(&format!("{name} {n}, {unit}"))).reduce(f64::min)
    }
}

/// Aircraft/vehicle state from `/state`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State(pub Flat);

impl State {
    pub fn valid(&self) -> bool { self.0.valid() }
    pub fn altitude_m(&self) -> Option<f64> { self.0.num("H, m") }
    pub fn tas_kmh(&self) -> Option<f64> { self.0.num("TAS, km/h") }
    pub fn ias_kmh(&self) -> Option<f64> { self.0.num("IAS, km/h") }
    pub fn mach(&self) -> Option<f64> { self.0.num("M") }
    pub fn aoa_deg(&self) -> Option<f64> { self.0.num("AoA, deg") }
    pub fn vy_ms(&self) -> Option<f64> { self.0.num("Vy, m/s") }
    pub fn ny(&self) -> Option<f64> { self.0.num("Ny") }
    pub fn fuel_kg(&self) -> Option<f64> { self.0.num("Mfuel, kg") }
    pub fn fuel_max_kg(&self) -> Option<f64> { self.0.num("Mfuel0, kg") }
    /// Highest engine throttle in percent. Above 100 means WEP (or afterburner) is engaged.
    pub fn throttle_pct(&self) -> Option<f64> { self.0.per_engine_max("throttle", "%") }
    /// The hottest engine's coolant; jets report none.
    pub fn water_temp_c(&self) -> Option<f64> { self.0.per_engine_max("water temp", "C") }
    /// The hottest engine's oil.
    /// A piston engine: only those have magnetos. Jets and helicopters report an oil
    /// temperature too, but it has no limit there.
    pub fn piston(&self) -> bool { self.0.num("magneto 1").is_some() }
    pub fn oil_temp_c(&self) -> Option<f64> { self.0.per_engine_max("oil temp", "C") }
    /// The most closed radiator ("radiator 1, %", one per engine); jets have none.
    pub fn radiator_pct(&self) -> Option<f64> { self.0.per_engine_min("radiator", "%") }
}

/// Cockpit / vehicle indicators from `/indicators`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Indicators(pub Flat);

impl Indicators {
    pub fn valid(&self) -> bool { self.0.valid() }
    /// `"air"`, `"tank"` or `"ship"`.
    pub fn army(&self) -> Option<&str> { self.0.str("army") }
    /// Internal vehicle id, e.g. `"p-51d-5"` or `"tankModels/germ_pzkpfw_IV_ausf_H"`.
    pub fn vehicle_type(&self) -> Option<&str> { self.0.str("type") }
    /// Heading. Real aircraft cockpits number their compass ("compass1" on a
    /// Bf 109 F-4); the mock and older builds say "compass".
    pub fn compass_deg(&self) -> Option<f64> { self.0.num("compass").or_else(|| self.0.num("compass1")) }
    pub fn speed(&self) -> Option<f64> { self.0.num("speed") }
    pub fn rpm(&self) -> Option<f64> { self.0.num("rpm") }
    pub fn crew_total(&self) -> Option<f64> { self.0.num("crew_total") }
    pub fn crew_current(&self) -> Option<f64> { self.0.num("crew_current") }
}

/// `/map_info.json`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MapInfo {
    #[serde(default)]
    pub valid: bool,
    #[serde(default)]
    pub map_min: Option<[f64; 2]>,
    #[serde(default)]
    pub map_max: Option<[f64; 2]>,
    #[serde(default)]
    pub grid_steps: Option<[f64; 2]>,
    #[serde(default)]
    pub grid_zero: Option<[f64; 2]>,
    /// Width and height of the battle grid in metres, from `grid_zero`. The
    /// map image is usually larger than the grid (Cargo Port: 4096 m image,
    /// 1800 m grid), so drawing stops here.
    #[serde(default)]
    pub grid_size: Option<[f64; 2]>,
    #[serde(default)]
    pub map_generation: Option<i64>,
}

impl MapInfo {
    /// Map size in metres along x and y, if known.
    pub fn size_m(&self) -> Option<(f64, f64)> {
        let (a, b) = (self.map_min?, self.map_max?);
        Some(((b[0] - a[0]).abs(), (b[1] - a[1]).abs()))
    }
}

/// One marker from `/map_obj.json`. Coordinates are normalised to 0..1 of the map.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MapObj {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub color: String,
    #[serde(rename = "color[]", default)]
    pub color_rgb: Option<[u8; 3]>,
    #[serde(default)]
    pub blink: Option<i64>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub dx: Option<f64>,
    #[serde(default)]
    pub dy: Option<f64>,
    // Airfields are drawn as a line from (sx, sy) to (ex, ey).
    #[serde(default)]
    pub sx: Option<f64>,
    #[serde(default)]
    pub sy: Option<f64>,
    #[serde(default)]
    pub ex: Option<f64>,
    #[serde(default)]
    pub ey: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Player,
    Friendly,
    Squad,
    Enemy,
    Neutral,
}

impl MapObj {
    pub fn rgb(&self) -> Option<[u8; 3]> {
        if let Some(c) = self.color_rgb {
            return Some(c);
        }
        let h = self.color.trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some([p(0)?, p(2)?, p(4)?])
    }

    /// Classify a marker by its colour. The game uses blue for allies, green for
    /// squadmates, red for enemies and yellow/orange for you.
    pub fn side(&self) -> Side {
        if self.icon == "Player" {
            return Side::Player;
        }
        let Some([r, g, b]) = self.rgb() else { return Side::Neutral };
        let (r, g, b) = (r as i32, g as i32, b as i32);
        if b > r + 40 && b > g {
            Side::Friendly
        } else if g > r + 40 && g > b + 40 {
            Side::Squad
        } else if r > g + 80 && r > b + 80 {
            Side::Enemy
        } else {
            Side::Neutral
        }
    }

    pub fn is_airfield(&self) -> bool {
        self.kind == "airfield"
    }
}

/// One kill-feed / HUD line from `/hudmsg`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HudMsg {
    pub id: i64,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub enemy: bool,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub time: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HudMsgs {
    #[serde(default)]
    pub events: Vec<HudMsg>,
    #[serde(default)]
    pub damage: Vec<HudMsg>,
}

/// One chat line from `/gamechat`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatMsg {
    pub id: i64,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub sender: String,
    #[serde(default)]
    pub enemy: bool,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub time: i64,
}

/// Called with `(path incl. query, raw response body)` for every successful
/// response, before parsing. Used for raw captures.
pub type Tap = Arc<dyn Fn(&str, &[u8]) + Send + Sync>;

#[derive(Clone)]
pub struct Client {
    base: String,
    http: reqwest::Client,
    tap: Option<Tap>,
}

impl Client {
    pub fn new(base: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(800))
            .no_proxy()
            .build()
            .expect("http client");
        Self { base: base.into().trim_end_matches('/').to_string(), http, tap: None }
    }

    /// Hand every raw response body to `tap` (see [`Tap`]).
    pub fn with_tap(mut self, tap: Tap) -> Self {
        self.tap = Some(tap);
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    async fn get_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let url = format!("{}{}", self.base, path);
        let body = self.http.get(url).send().await?.error_for_status()?.bytes().await?.to_vec();
        if let Some(tap) = &self.tap {
            tap(path, &body);
        }
        Ok(body)
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(serde_json::from_slice(&self.get_bytes(path).await?)?)
    }

    pub async fn state(&self) -> Result<State> { self.get("/state").await }
    pub async fn indicators(&self) -> Result<Indicators> { self.get("/indicators").await }
    pub async fn map_info(&self) -> Result<MapInfo> { self.get("/map_info.json").await }
    pub async fn map_objects(&self) -> Result<Vec<MapObj>> { self.get("/map_obj.json").await }
    pub async fn mission(&self) -> Result<Value> { self.get("/mission.json").await }

    pub async fn hudmsg(&self, last_evt: i64, last_dmg: i64) -> Result<HudMsgs> {
        self.get(&format!("/hudmsg?lastEvt={last_evt}&lastDmg={last_dmg}")).await
    }

    pub async fn gamechat(&self, last_id: i64) -> Result<Vec<ChatMsg>> {
        self.get(&format!("/gamechat?lastId={last_id}")).await
    }

    /// Raw map image bytes (PNG/JPEG) for the current battle.
    pub async fn map_image(&self, generation: Option<i64>) -> Result<Vec<u8>> {
        match generation {
            Some(g) => self.get_bytes(&format!("/map.img?gen={g}")).await,
            None => self.get_bytes("/map.img").await,
        }
    }
}

/// Raw capture format: one JSON object per line,
/// `{"t": seconds since capture start, "path": "/state", "body": "<raw text>"}`.
/// The body is kept as the exact text the game sent (even if it isn't valid
/// JSON) so captures can become parser fixtures. `/map.img` is saved next to
/// the capture as `map.img` instead.
pub mod capture {
    use std::io::BufRead;
    use std::path::Path;

    use serde::{Deserialize, Serialize};

    pub const FILE_NAME: &str = "raw.jsonl";
    pub const MAP_IMAGE: &str = "map.img";

    #[derive(Debug, Clone, Serialize, Deserialize)]
    pub struct Entry {
        pub t: f64,
        pub path: String,
        pub body: String,
    }

    impl Entry {
        /// Path without the query string, e.g. `/hudmsg`.
        pub fn endpoint(&self) -> &str {
            self.path.split('?').next().unwrap_or(&self.path)
        }
    }

    /// Read a capture file (or a capture folder holding `raw.jsonl`).
    /// Unreadable lines are skipped, so a capture cut off mid-write still loads.
    pub fn read(path: &Path) -> anyhow::Result<Vec<Entry>> {
        let file = if path.is_dir() { path.join(FILE_NAME) } else { path.to_path_buf() };
        let f = std::io::BufReader::new(std::fs::File::open(&file)?);
        Ok(f.lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_state_keys_with_units() {
        let s: State = serde_json::from_str(
            r#"{"valid":true,"H, m":1500,"TAS, km/h":540.5,"throttle 1, %":110,"Vy, m/s":12.0}"#,
        )
        .unwrap();
        assert!(s.valid());
        assert_eq!(s.altitude_m(), Some(1500.0));
        assert_eq!(s.throttle_pct(), Some(110.0));
    }

    #[test]
    fn reads_the_hottest_engine_and_jets_without_coolant() {
        // A twin with engine 2 overheating, and a jet that reports thrust, no coolant.
        let twin: State = serde_json::from_str(
            r#"{"valid":true,"throttle 1, %":100,"throttle 2, %":100,"water temp 1, C":95,"water temp 2, C":121,"oil temp 1, C":80,"oil temp 2, C":84}"#,
        )
        .unwrap();
        assert_eq!(twin.water_temp_c(), Some(121.0));
        assert_eq!(twin.oil_temp_c(), Some(84.0));
        let jet: State = serde_json::from_str(r#"{"valid":true,"throttle 1, %":104,"thrust 1, kgs":2400,"Mfuel, kg":900}"#).unwrap();
        assert_eq!(jet.water_temp_c(), None);
        assert_eq!(jet.throttle_pct(), Some(104.0));
    }

    #[test]
    fn reads_grid_size_smaller_than_the_map() {
        // Real Cargo Port: a 4096 m map image with an 1800 m battle grid.
        let m: MapInfo = serde_json::from_str(
            r#"{"grid_size":[1800.000122070312,1800.000122070312],"grid_steps":[250.0,250.0],"grid_zero":[-592.95,894.55],"hud_type":1,"map_generation":3,"map_max":[2048.0,2048.0],"map_min":[-2048.0,-2048.0],"valid":true}"#,
        )
        .unwrap();
        let g = m.grid_size.unwrap();
        assert!((g[0] - 1800.0).abs() < 0.01);
        assert!(g[0] < m.map_max.unwrap()[0] - m.map_min.unwrap()[0]);
    }

    #[test]
    fn classifies_marker_colours() {
        let m = |c: &str, icon: &str| MapObj { color: c.into(), icon: icon.into(), ..Default::default() };
        assert_eq!(m("#174DFF", "Fighter").side(), Side::Friendly);
        assert_eq!(m("#fa0C00", "Fighter").side(), Side::Enemy);
        assert_eq!(m("#67F31F", "Fighter").side(), Side::Squad);
        assert_eq!(m("#faC81E", "Player").side(), Side::Player);
    }
}

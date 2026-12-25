//! ThunderSpots (<https://thunderspots.com>, a free fan project by Narzgel WT):
//! where players score most on each Ground RB Domination map, learnt from real
//! replays. We recognise the map you're on from the game's own map data, work out
//! which spawn is yours, and show that side's best spot (and the enemy side's),
//! with a link to the full analysis on the site.
//!
//! Recognising the map: ThunderSpots places everything in the game's map-grid
//! frame, `(world − grid_zero) / metres` with y pointing down. The capture zones
//! the game lists in `/map_obj.json` therefore land exactly on the site's zone
//! positions once we find the right `metres`, which we solve from the zones
//! themselves. A map counts as recognised only when every zone matches.
//!
//! What we fetch: `data/maps.json` (8 KB, refreshed daily) and, once per map and
//! site version, that map's `data/<map>.json` for its spawn points and grid size.
//! Only those few fields are kept on disk. Nothing about you is sent.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use wt_api::{MapInfo, MapObj, Side};

pub const SITE: &str = "https://thunderspots.com/";
const INDEX_MAX_AGE: Duration = Duration::from_secs(24 * 3600);
/// Largest distance (in map-frame units, 1 = the whole grid) between a zone the
/// game reports and the site's zone for the map to count as recognised. Matches
/// on real battles are within 0.001.
const ZONE_TOLERANCE: f64 = 0.01;

// ---------------------------------------------------------------- site data

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Index {
    #[serde(default)]
    pub v: Option<serde_json::Value>,
    pub maps: Vec<IndexMap>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IndexMap {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub replays: Option<u32>,
    #[serde(default)]
    pub zones: BTreeMap<String, [f64; 2]>,
    #[serde(default)]
    pub best: Option<PerSide<Option<BestSpot>>>,
    #[serde(default)]
    pub sides: Option<PerSide<String>>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct PerSide<T> {
    pub north: T,
    pub south: T,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BestSpot {
    /// Grid square, e.g. "E4".
    pub sq: String,
    /// Mean points scored by first lives that passed through it.
    pub sp: f64,
    /// Gain over that side's average first life (0.8 = +80%).
    pub vs: f64,
    /// Position in the map-grid frame.
    pub x: f64,
    pub y: f64,
}

/// The few fields we keep from a map's own data file.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Detail {
    pub metres: f64,
    /// Grid square size as a fraction of `metres`.
    pub grid_step: f64,
    pub spawns: PerSide<Vec<[f64; 2]>>,
    /// Each side's best squares in the site's own order (its `ranked` list),
    /// at most [`TOP_N`], with the side's average first-life score.
    #[serde(default)]
    pub top: PerSide<Vec<RankedSquare>>,
    #[serde(default)]
    pub mean_sp: PerSide<f64>,
}

/// How many squares per side the app shows.
pub const TOP_N: usize = 3;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct RankedSquare {
    pub sq: String,
    /// Mean points of first lives that passed through it.
    pub sp: f64,
    /// Where it is, in the site's words ("200 m south-east of B").
    #[serde(default)]
    pub near: Option<String>,
}

#[derive(Deserialize)]
struct RawDetail {
    metres: f64,
    grid: RawGrid,
    spawns: PerSide<Vec<[f64; 2]>>,
    /// Position units per map: `dw` is in 1/q of the map.
    #[serde(default = "default_q")]
    q: f64,
    #[serde(default)]
    zones: BTreeMap<String, [f64; 2]>,
    #[serde(default)]
    sides: Option<PerSide<String>>,
    #[serde(default)]
    rules: RawRules,
    /// Every first life the site has, one array per field.
    #[serde(default)]
    lives: RawLives,
    /// The site's published ranking, on the maps that have one: only its
    /// wording of where a square is ("200 m south-east of B") is used.
    #[serde(default)]
    check: Option<PerSide<RawCheck>>,
}

fn default_q() -> f64 {
    10000.0
}

#[derive(Deserialize)]
struct RawRules {
    min_players: usize,
    min_scored: usize,
}

impl Default for RawRules {
    fn default() -> Self {
        RawRules { min_players: 15, min_scored: 25 }
    }
}

#[derive(Deserialize, Default)]
struct RawLives {
    /// 0 north, 1 south.
    #[serde(default)]
    s: Vec<Option<f64>>,
    /// The player's identity was confirmed.
    #[serde(default)]
    ok: Vec<Option<f64>>,
    /// An anti-air vehicle (left out of the spots).
    #[serde(default)]
    aa: Vec<Option<f64>>,
    /// Points scored by the first death.
    #[serde(default)]
    sp: Vec<Option<f64>>,
    /// Where the life spent its time, in 1/q of the map.
    #[serde(default)]
    dw: Vec<Option<[f64; 2]>>,
    /// The square that life counts for (row * stride + column).
    #[serde(default)]
    dq: Vec<Option<usize>>,
}

#[derive(Deserialize, Default)]
struct RawCheck {
    #[serde(default)]
    areas: HashMap<String, RawArea>,
}

#[derive(Deserialize)]
struct RawArea {
    #[serde(rename = "where", default)]
    near: Option<String>,
}

/// Python's round(): halves go to the even number. The site rounds this way,
/// so the points here equal the site's.
fn round_half_even(x: f64) -> f64 {
    let f = x.floor();
    if (x - f - 0.5).abs() < 1e-9 {
        if f % 2.0 == 0.0 { f } else { f + 1.0 }
    } else {
        x.round()
    }
}

impl RawDetail {
    /// Rank one side's squares the way the site does (its `spots()` in app.js):
    /// confirmed, non-AA first lives with a position, grouped by their square;
    /// a square needs `min_players` lives and `min_scored` known scores, and
    /// the order is mean points, best first. Returns the top [`TOP_N`] and the
    /// side's own mean points.
    fn rank(&self, south: bool) -> (Vec<RankedSquare>, f64) {
        let l = &self.lives;
        let flag = |v: &Vec<Option<f64>>, i: usize| v.get(i).copied().flatten().is_some_and(|x| x != 0.0);
        let mut team = Vec::new();
        let mut order: Vec<usize> = Vec::new();
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..l.s.len() {
            if flag(&l.s, i) != south || !flag(&l.ok, i) || flag(&l.aa, i) || l.dw.get(i).copied().flatten().is_none() {
                continue;
            }
            if let Some(sp) = l.sp.get(i).copied().flatten() {
                team.push(sp);
            }
            if let Some(q) = l.dq.get(i).copied().flatten() {
                groups.entry(q).or_insert_with(|| {
                    order.push(q);
                    Vec::new()
                });
                groups.get_mut(&q).unwrap().push(i);
            }
        }
        let mean = |v: &[f64]| round_half_even(v.iter().sum::<f64>() / v.len() as f64);
        let team = if team.is_empty() { 0.0 } else { mean(&team) };
        let units = 1000.0 / self.q;
        let mut ranked: Vec<(f64, RankedSquare)> = Vec::new();
        for q in order {
            let members = &groups[&q];
            if members.len() < self.rules.min_players {
                continue;
            }
            let sp: Vec<f64> = members.iter().filter_map(|&i| l.sp.get(i).copied().flatten()).collect();
            if sp.len() < self.rules.min_scored {
                continue;
            }
            let sq = self.square_name(q);
            let near = self.check.as_ref().and_then(|c| {
                let side = if south { &c.south } else { &c.north };
                side.areas.get(&sq).and_then(|a| a.near.clone())
            });
            let near = near.or_else(|| {
                let n = members.len() as f64;
                let (x, y) = members.iter().fold((0.0, 0.0), |(x, y), &i| {
                    let p = l.dw[i].unwrap_or_default();
                    (x + p[0] * units, y + p[1] * units)
                });
                self.describe(x / n, y / n)
            });
            let sp = mean(&sp);
            ranked.push((sp, RankedSquare { sq, sp, near }));
        }
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        (ranked.into_iter().take(TOP_N).map(|(_, r)| r).collect(), team)
    }

    fn square_name(&self, q: usize) -> String {
        let stride = self.grid.stride.unwrap_or(16).max(1);
        let letters = self.grid.letters.as_deref().unwrap_or("ABCDEFGHIJKLMNOP");
        let row = letters.chars().nth(q / stride).unwrap_or('?');
        format!("{row}{}", q % stride + 1)
    }

    /// Where a point is, in the site's words (its `describe()`): from the
    /// nearest capture zone or spawn, "on B" within 120 m, else
    /// "200 m south-east of B". x, y in thousandths of the map, y down.
    fn describe(&self, x: f64, y: f64) -> Option<String> {
        let mut best: Option<(f64, String, f64, f64, bool)> = None;
        let mut pick = |name: String, px: f64, py: f64, zone: bool| {
            let d = (x - px).hypot(y - py);
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, name, px, py, zone));
            }
        };
        for (z, p) in &self.zones {
            pick(z.clone(), p[0] * 1000.0, p[1] * 1000.0, true);
        }
        for (south, spawns) in [(false, &self.spawns.north), (true, &self.spawns.south)] {
            let word = match &self.sides {
                Some(s) => if south { s.south.clone() } else { s.north.clone() },
                None => if south { "South".into() } else { "North".into() },
            };
            for p in spawns {
                pick(format!("the {} spawn", word.to_lowercase()), p[0] * 1000.0, p[1] * 1000.0, false);
            }
        }
        let (d, name, bx, by, zone) = best?;
        let m = d / 1000.0 * self.metres;
        if m <= 120.0 {
            return Some(if zone { format!("on {name}") } else { format!("at {name}") });
        }
        const DIRS: [&str; 8] = ["east", "north-east", "north", "north-west", "west", "south-west", "south", "south-east"];
        let ang = ((-(y - by)).atan2(x - bx).to_degrees() + 360.0) % 360.0;
        let dir = DIRS[((ang + 22.5) / 45.0).floor() as usize % 8];
        Some(format!("{} m {dir} of {name}", (m / 50.0).round() * 50.0))
    }

    fn into_detail(self) -> Detail {
        let (north, north_mean) = self.rank(false);
        let (south, south_mean) = self.rank(true);
        Detail {
            metres: self.metres,
            grid_step: self.grid.step,
            spawns: self.spawns,
            top: PerSide { north, south },
            mean_sp: PerSide { north: north_mean, south: south_mean },
        }
    }
}

#[derive(Deserialize)]
struct RawGrid {
    step: f64,
    #[serde(default)]
    letters: Option<String>,
    #[serde(default)]
    stride: Option<usize>,
}

// ---------------------------------------------------------------- what the UI gets

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SpotsView {
    pub key: String,
    pub name: String,
    pub mode: String,
    /// The map's page on the site.
    pub url: String,
    /// "north" or "south" in the site's terms, if your spawn was recognised.
    pub side: Option<String>,
    /// What the site calls your side ("North", "West", "South-east", ...).
    pub side_label: Option<String>,
    pub enemy_label: Option<String>,
    /// Your side's best spot.
    pub best: Option<SpotView>,
    /// The enemy side's best spot: where the stats say they like to be.
    pub enemy_best: Option<SpotView>,
    /// Each side's top squares: yours first, then the enemy's; North then South
    /// while your side isn't known.
    pub teams: Vec<TeamTop>,
    pub replays: Option<u32>,
    /// The game grid the squares are named in (world metres): its origin and
    /// cell size. A plane in a ground battle gets a bigger air map with another
    /// grid, where "C2" is somewhere else, so the UI only marks squares on a
    /// map with this grid.
    pub grid_zero: [f64; 2],
    pub grid_step: f64,
    /// The capture zones' letters and where they are on the map image: the game
    /// draws the zones without saying which is which.
    pub zones: Vec<(String, [f64; 2])>,
}

/// One side's best squares.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TeamTop {
    /// "north" or "south" in the site's terms.
    pub side: String,
    /// What the site calls it ("North", "South-east", …).
    pub label: String,
    /// Your side, the enemy's, or unknown (your spawn not recognised yet).
    pub yours: Option<bool>,
    pub spots: Vec<RankedSpot>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RankedSpot {
    /// 1, 2, 3.
    pub rank: u8,
    pub sq: String,
    pub points: f64,
    /// Percent above that side's average first life.
    pub gain_pct: f64,
    pub near: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SpotView {
    pub sq: String,
    pub points: f64,
    /// Percent above that side's average first life.
    pub gain_pct: f64,
    /// Position on the game's map image (0..1, like `/map_obj.json`).
    pub uv: [f64; 2],
}

// ---------------------------------------------------------------- geometry

/// The game's map frame for one battle.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    min: [f64; 2],
    max: [f64; 2],
    zero: [f64; 2],
    step: f64,
}

impl Frame {
    pub fn from_info(i: &MapInfo) -> Option<Self> {
        let (min, max, zero) = (i.map_min?, i.map_max?, i.grid_zero?);
        let step = i.grid_steps.map(|s| s[0]).unwrap_or(0.0);
        (max[0] > min[0] && max[1] > min[1]).then_some(Self { min, max, zero, step })
    }

    fn world(self, u: f64, v: f64) -> [f64; 2] {
        [self.min[0] + u * (self.max[0] - self.min[0]), self.max[1] - v * (self.max[1] - self.min[1])]
    }

    /// Game map position (0..1) → site frame for a map `metres` across.
    fn to_site(self, u: f64, v: f64, metres: f64) -> [f64; 2] {
        let w = self.world(u, v);
        [(w[0] - self.zero[0]) / metres, (self.zero[1] - w[1]) / metres]
    }

    /// Site frame → game map position (0..1).
    pub fn to_map(self, x: f64, y: f64, metres: f64) -> [f64; 2] {
        let w = [self.zero[0] + x * metres, self.zero[1] - y * metres];
        [(w[0] - self.min[0]) / (self.max[0] - self.min[0]), (self.max[1] - w[1]) / (self.max[1] - self.min[1])]
    }
}

/// How far each of our zones is from the nearest of the site's zones, worst case.
fn zone_error(frame: &Frame, ours: &[[f64; 2]], theirs: &[[f64; 2]], metres: f64) -> f64 {
    ours.iter()
        .map(|z| {
            let p = frame.to_site(z[0], z[1], metres);
            theirs.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// Find the site map whose zones match the battle's capture zones, and the map
/// size (`metres`) that makes them match. Needs at least two zones, the same
/// number of zones, and every zone within [`ZONE_TOLERANCE`].
pub fn identify<'a>(maps: &'a [IndexMap], frame: &Frame, zones: &[[f64; 2]]) -> Option<(&'a IndexMap, f64)> {
    if zones.len() < 2 {
        return None;
    }
    let mut best: Option<(&IndexMap, f64, f64)> = None;
    for m in maps {
        let theirs: Vec<[f64; 2]> = m.zones.values().copied().collect();
        if theirs.len() != zones.len() {
            continue;
        }
        // Each pairing of one of our zones with one of theirs proposes a size.
        for z in zones {
            let w = frame.world(z[0], z[1]);
            for q in &theirs {
                for metres in [(w[0] - frame.zero[0]) / q[0], (frame.zero[1] - w[1]) / q[1]] {
                    if !(200.0..=20_000.0).contains(&metres) || !metres.is_finite() {
                        continue;
                    }
                    let err = zone_error(frame, zones, &theirs, metres);
                    if err < ZONE_TOLERANCE && best.is_none_or(|b| err < b.2) {
                        best = Some((m, metres, err));
                    }
                }
            }
        }
    }
    best.map(|(m, metres, _)| (m, metres))
}

/// Which spawn is yours: each friendly tank spawn point votes for the side whose
/// site spawn is closest; your own position breaks a tie or stands in when the
/// map shows no friendly spawns.
pub fn side_of(frame: &Frame, d: &Detail, friendly_spawns: &[[f64; 2]], me: Option<[f64; 2]>) -> Option<&'static str> {
    let nearest = |p: [f64; 2]| {
        let s = frame.to_site(p[0], p[1], d.metres);
        let dist = |pts: &[[f64; 2]]| pts.iter().map(|q| (s[0] - q[0]).hypot(s[1] - q[1])).fold(f64::INFINITY, f64::min);
        let (n, so) = (dist(&d.spawns.north), dist(&d.spawns.south));
        if n.is_finite() || so.is_finite() { Some(if n <= so { 1i32 } else { -1 }) } else { None }
    };
    let mut votes: i32 = friendly_spawns.iter().filter_map(|p| nearest(*p)).sum();
    if votes == 0 {
        votes = me.and_then(nearest).unwrap_or(0);
    }
    match votes.signum() {
        1 => Some("north"),
        -1 => Some("south"),
        _ => None,
    }
}

/// Everything the battle tells us about the map, taken from the game's data.
#[derive(Debug, Clone)]
pub struct MapFacts {
    pub frame: Frame,
    pub zones: Vec<[f64; 2]>,
    pub friendly_spawns: Vec<[f64; 2]>,
    pub me: Option<[f64; 2]>,
}

impl MapFacts {
    pub fn read(info: &MapInfo, objs: &[MapObj]) -> Option<Self> {
        let frame = Frame::from_info(info)?;
        let pos = |o: &MapObj| Some([o.x?, o.y?]);
        let zones: Vec<[f64; 2]> = objs.iter().filter(|o| o.kind == "capture_zone").filter_map(pos).collect();
        let friendly_spawns = objs
            .iter()
            .filter(|o| o.kind.starts_with("respawn_base_tank") && matches!(o.side(), Side::Friendly | Side::Squad))
            .filter_map(pos)
            .collect();
        let me = objs.iter().find(|o| o.icon == "Player").and_then(pos);
        (!zones.is_empty()).then_some(Self { frame, zones, friendly_spawns, me })
    }
}

/// Why a battle's map has no ThunderSpots view, said in the Map panel so an
/// empty panel never looks broken.
#[derive(Debug, Clone, PartialEq)]
pub enum Miss {
    /// One capture zone (Conquest): the site only covers three-zone Domination.
    OneZone,
    /// No site map has these zones; the site covers this many maps.
    NotCovered(usize),
    /// Zones matched a site map but its size or grid didn't.
    Mismatch(String),
    /// The site couldn't be reached and nothing was cached.
    Unreachable,
}

impl Miss {
    pub fn note(&self) -> String {
        match self {
            Miss::OneZone => "ThunderSpots has no data for this mode: it only covers Domination (three capture zones).".into(),
            Miss::NotCovered(n) => format!("This map isn't on ThunderSpots yet (it covers {n} Domination maps)."),
            Miss::Mismatch(name) => format!("This map looked like {name} on ThunderSpots but didn't line up exactly, so its spots aren't shown."),
            Miss::Unreachable => "ThunderSpots couldn't be reached this battle.".into(),
        }
    }
}

/// Build the view for a recognised map.
pub fn view(m: &IndexMap, d: &Detail, facts: &MapFacts) -> SpotsView {
    let side = side_of(&facts.frame, d, &facts.friendly_spawns, facts.me);
    let label = |s: &str| m.sides.as_ref().map(|x| if s == "north" { x.north.clone() } else { x.south.clone() });
    let spot = |s: &str| {
        let b = m.best.as_ref().and_then(|b| if s == "north" { b.north.as_ref() } else { b.south.as_ref() })?;
        Some(SpotView {
            sq: b.sq.clone(),
            points: b.sp.round(),
            gain_pct: (b.vs * 100.0).round(),
            uv: facts.frame.to_map(b.x, b.y, d.metres),
        })
    };
    let enemy = side.map(|s| if s == "north" { "south" } else { "north" });
    let team = |s: &str, yours: Option<bool>| {
        let (top, mean) = if s == "north" { (&d.top.north, d.mean_sp.north) } else { (&d.top.south, d.mean_sp.south) };
        TeamTop {
            side: s.to_string(),
            label: label(s).unwrap_or_else(|| if s == "north" { "North".into() } else { "South".into() }),
            yours,
            spots: top
                .iter()
                .enumerate()
                .map(|(i, r)| RankedSpot {
                    rank: i as u8 + 1,
                    sq: r.sq.clone(),
                    points: r.sp.round(),
                    gain_pct: if mean > 0.0 { ((r.sp - mean) / mean * 100.0).round() } else { 0.0 },
                    near: r.near.clone(),
                })
                .collect(),
        }
    };
    let teams: Vec<TeamTop> = match (side, enemy) {
        (Some(s), Some(e)) => vec![team(s, Some(true)), team(e, Some(false))],
        _ => vec![team("north", None), team("south", None)],
    }
    .into_iter()
    .filter(|t| !t.spots.is_empty())
    .collect();
    SpotsView {
        key: m.key.clone(),
        name: m.name.clone(),
        mode: m.mode.clone(),
        url: format!("{SITE}#{}/spots", m.key),
        side: side.map(str::to_string),
        side_label: side.and_then(label),
        enemy_label: enemy.and_then(label),
        best: side.and_then(spot),
        enemy_best: enemy.and_then(spot),
        teams,
        replays: m.replays,
        grid_zero: facts.frame.zero,
        grid_step: facts.frame.step,
        zones: m.zones.iter().map(|(name, p)| (name.clone(), facts.frame.to_map(p[0], p[1], d.metres))).collect(),
    }
}

// ---------------------------------------------------------------- fetching and cache

pub struct ThunderSpots {
    http: reqwest::Client,
    dir: PathBuf,
    index: tokio::sync::Mutex<Option<(Instant, Index)>>,
    details: tokio::sync::Mutex<HashMap<String, Detail>>,
}

impl ThunderSpots {
    pub fn new(dir: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("WT-Companion/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("http client");
        Self { http, dir, index: Default::default(), details: Default::default() }
    }

    fn version_tag(idx: &Index) -> String {
        idx.v.as_ref().map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default()
    }

    async fn get(&self, path: &str) -> anyhow::Result<String> {
        let r = self.http.get(format!("{SITE}{path}")).send().await?.error_for_status()?;
        Ok(r.text().await?)
    }

    /// The site's map list: memory, then disk (if under a day old), then the site,
    /// falling back to an old copy on disk when the site can't be reached.
    async fn index(&self) -> Option<Index> {
        let mut g = self.index.lock().await;
        if let Some((at, idx)) = g.as_ref() {
            if at.elapsed() < INDEX_MAX_AGE {
                return Some(idx.clone());
            }
        }
        let file = self.dir.join("maps.json");
        let fresh = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < INDEX_MAX_AGE);
        let cached = || std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Index>(&s).ok());
        let idx = if fresh {
            cached()
        } else {
            match self.get("data/maps.json").await.and_then(|s| Ok(serde_json::from_str::<Index>(&s)?)) {
                Ok(idx) => {
                    let _ = std::fs::create_dir_all(&self.dir);
                    let _ = std::fs::write(&file, serde_json::to_string(&idx).unwrap_or_default());
                    Some(idx)
                }
                Err(e) => {
                    tracing::warn!("thunderspots: map list unavailable ({e})");
                    cached()
                }
            }
        }?;
        *g = Some((Instant::now(), idx.clone()));
        Some(idx)
    }

    async fn detail(&self, key: &str, version: &str) -> Option<Detail> {
        if let Some(d) = self.details.lock().await.get(key) {
            return Some(d.clone());
        }
        // ".2": this copy carries each side's ranked squares; older copies don't.
        let file = self.dir.join(format!("{key}.2.json"));
        #[derive(Deserialize, Serialize)]
        struct Stored {
            version: String,
            detail: Detail,
        }
        let stored = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Stored>(&s).ok());
        let d = match stored {
            Some(s) if s.version == version => s.detail,
            stale => match self.get(&format!("data/{key}.json?v={version}")).await.and_then(|s| Ok(serde_json::from_str::<RawDetail>(&s)?)) {
                Ok(r) => {
                    let detail = r.into_detail();
                    let s = Stored { version: version.to_string(), detail: detail.clone() };
                    let _ = std::fs::create_dir_all(&self.dir);
                    let _ = std::fs::write(&file, serde_json::to_string(&s).unwrap_or_default());
                    detail
                }
                Err(e) => {
                    tracing::warn!("thunderspots: {key} unavailable ({e})");
                    stale?.detail
                }
            },
        };
        self.details.lock().await.insert(key.to_string(), d.clone());
        Some(d)
    }

    /// Recognise the battle's map and build its view, or say why there is none.
    pub async fn lookup(&self, facts: &MapFacts) -> Result<SpotsView, Miss> {
        if facts.zones.len() < 2 {
            return Err(Miss::OneZone);
        }
        let idx = self.index().await.ok_or(Miss::Unreachable)?;
        let (m, metres) = identify(&idx.maps, &facts.frame, &facts.zones).ok_or(Miss::NotCovered(idx.maps.len()))?;
        let d = self.detail(&m.key, &Self::version_tag(&idx)).await.ok_or(Miss::Unreachable)?;
        // The solved size and grid must agree with the map's own data.
        let size_ok = (metres - d.metres).abs() / d.metres < 0.01;
        let grid_ok = facts.frame.step <= 0.0 || (d.grid_step * d.metres - facts.frame.step).abs() < 2.0;
        if !(size_ok && grid_ok) {
            tracing::info!("thunderspots: {} looked close but its size or grid differs; not using it", m.key);
            return Err(Miss::Mismatch(m.name.clone()));
        }
        let v = view(m, &d, facts);
        tracing::info!("thunderspots: map {} ({}), your side {:?}", v.name, v.mode, v.side);
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values below are from real battles captured on 2026-12-11 and from the
    // site's data for the same maps.

    fn frame(min: f64, max: f64, zero: [f64; 2], step: f64) -> Frame {
        Frame { min: [min, min], max: [max, max], zero, step }
    }

    fn idx_map(key: &str, zones: [[f64; 2]; 3]) -> IndexMap {
        IndexMap {
            key: key.into(),
            name: key.into(),
            mode: "Domination".into(),
            replays: Some(150),
            zones: [("A", zones[0]), ("B", zones[1]), ("C", zones[2])].into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            best: Some(PerSide {
                north: Some(BestSpot { sq: "E4".into(), sp: 811.0, vs: 0.806, x: 0.4846, y: 0.6075 }),
                south: Some(BestSpot { sq: "D4".into(), sp: 711.0, vs: 0.634, x: 0.4919, y: 0.4951 }),
            }),
            sides: Some(PerSide { north: "North".into(), south: "South".into() }),
        }
    }

    fn site_maps() -> Vec<IndexMap> {
        // Every map on the site (zones from its data/maps.json).
        vec![
            idx_map("mozdok", [[0.1374, 0.4415], [0.4417, 0.3801], [0.7372, 0.4503]]),
            idx_map("normandy", [[0.5701, 0.169], [0.5077, 0.5076], [0.5104, 0.844]]),
            idx_map("testsite", [[0.2249, 0.4927], [0.4924, 0.4927], [0.7502, 0.5095]]),
            idx_map("attica", [[0.1877, 0.5], [0.5, 0.5], [0.8123, 0.5]]),
            idx_map("cargoport", [[0.1804, 0.4967], [0.43, 0.497], [0.9192, 0.4942]]),
            idx_map("japan", [[0.1647, 0.3337], [0.5169, 0.4948], [0.873, 0.6399]]),
            idx_map("flanders", [[0.2159, 0.5036], [0.4991, 0.5075], [0.7711, 0.4992]]),
            idx_map("sinai", [[0.1676, 0.4543], [0.436, 0.4694], [0.9109, 0.4453]]),
            idx_map("rhine", [[0.3571, 0.4838], [0.8373, 0.4004], [0.7549, 0.7997]]),
            idx_map("iberian", [[0.7187, 0.2813], [0.5001, 0.4999], [0.2812, 0.7188]]),
            idx_map("finland", [[0.2918, 0.4924], [0.4917, 0.4679], [0.7764, 0.4647]]),
            idx_map("alaska", [[0.126, 0.502], [0.3663, 0.5023], [0.698, 0.499]]),
            idx_map("americandesert", [[0.2882, 0.6889], [0.4888, 0.514], [0.7644, 0.2993]]),
            idx_map("carpathians", [[0.4643, 0.4389], [0.5928, 0.5902], [0.7729, 0.7354]]),

        ]
    }

    #[test]
    fn recognises_real_battles() {
        let maps = site_maps();
        let flanders = frame(0.0, 2048.0, [124.0, 1924.0], 250.0);
        let (m, metres) = identify(&maps, &flanders, &[[0.2503, 0.5032], [0.4992, 0.5066], [0.7383, 0.4993]]).unwrap();
        assert_eq!(m.key, "flanders");
        assert!((metres - 1800.0).abs() < 5.0, "{metres}");

        let sinai = frame(0.0, 4096.0, [2461.8, 2892.95], 200.0);
        let (m, metres) = identify(&maps, &sinai, &[[0.6624, 0.4601], [0.7607, 0.4656], [0.9346, 0.4568]]).unwrap();
        assert_eq!(m.key, "sinai");
        assert!((metres - 1500.0).abs() < 5.0, "{metres}");

        let cargo = frame(-2048.0, 2048.0, [-592.95, 894.55], 250.0);
        let (m, _) = identify(&maps, &cargo, &[[0.4345, 0.4999], [0.5442, 0.5], [0.7592, 0.4988]]).unwrap();
        assert_eq!(m.key, "cargoport");
    }

    #[test]
    fn leaves_unknown_maps_and_one_zone_modes_alone() {
        let maps = site_maps();
        // Two battles on maps the site doesn't cover.
        let a = frame(-2048.0, 2048.0, [-908.08, 655.63], 200.0);
        assert!(identify(&maps, &a, &[[0.3382, 0.5206], [0.4616, 0.5223], [0.5929, 0.5212]]).is_none());
        let b = frame(-2048.0, 2048.0, [-799.7, 653.0], 300.0);
        assert!(identify(&maps, &b, &[[0.476, 0.4932], [0.5909, 0.601], [0.7022, 0.7108]]).is_none());
        // A single zone (conquest) proves nothing.
        let c = frame(1119.87, 2919.87, [1124.04, 3694.04], 250.0);
        assert!(identify(&maps, &c, &[[0.168, 0.517]]).is_none());
    }

    #[test]
    fn ranks_each_sides_squares_like_the_site() {
        // Five lives per square, the rules lowered to match. North (s 0):
        // E4 (q 67) scores 700 on average, E6 (q 69) 900 but on too few known
        // scores, D5 (q 52) 500, D1 (q 48) 400; one AA life and one unconfirmed
        // life don't count. South has nobody.
        let mut s = vec![];
        let mut ok = vec![];
        let mut aa = vec![];
        let mut sp = vec![];
        let mut dw = vec![];
        let mut dq = vec![];
        let mut add = |q: usize, score: Option<f64>, at: [f64; 2], good: bool, anti_air: bool| {
            s.push(0);
            ok.push(good as u8);
            aa.push(anti_air as u8);
            sp.push(score);
            dw.push(at);
            dq.push(q);
        };
        for k in 0..5 {
            add(67, Some(650.0 + 25.0 * k as f64), [4700.0, 6100.0], true, false); // 700, 200 m east-ish of B
            add(69, if k < 2 { Some(900.0) } else { None }, [5000.0, 7600.0], true, false);
            add(52, Some(500.0), [3700.0, 5000.0], true, false); // on B
            add(48, Some(400.0), [3700.0, 1300.0], true, false); // near the north spawn
        }
        add(52, Some(5000.0), [3700.0, 5000.0], true, true); // AA
        add(52, Some(5000.0), [3700.0, 5000.0], false, false); // unconfirmed
        let raw: RawDetail = serde_json::from_value(serde_json::json!({
            "metres": 1500, "q": 10000, "grid": {"step": 0.133333, "letters": "ABCDEFGHIJKLMNOP", "stride": 16},
            "zones": {"A": [0.126, 0.502], "B": [0.3663, 0.5023], "C": [0.698, 0.499]},
            "spawns": {"north": [[0.3746, 0.1047]], "south": [[0.2898, 0.872]]},
            "sides": {"north": "North", "south": "South"},
            "rules": {"min_players": 5, "min_scored": 3},
            "lives": {"s": s, "ok": ok, "aa": aa, "sp": sp, "dw": dw, "dq": dq},
            "check": {"north": {"areas": {"E4": {"where": "200 m south-east of B"}}}, "south": {"areas": {}}}
        }))
        .unwrap();
        let d = raw.into_detail();
        let top: Vec<_> = d.top.north.iter().map(|r| (r.sq.as_str(), r.sp, r.near.as_deref().unwrap_or(""))).collect();
        assert_eq!(top, [("E4", 700.0, "200 m south-east of B"), ("D5", 500.0, "on B"), ("D1", 400.0, "at the north spawn")]);
        // The side's mean takes every counted life, the ones in unranked squares too.
        assert_eq!(d.mean_sp.north, round_half_even((5.0 * 700.0 + 2.0 * 900.0 + 5.0 * 500.0 + 5.0 * 400.0) / 17.0));
        assert!(d.top.south.is_empty());
        assert_eq!((round_half_even(2.5), round_half_even(3.5), round_half_even(2.4)), (2.0, 4.0, 2.0));
    }

    #[test]
    fn finds_your_spawn_and_places_spots_on_the_game_map() {
        let f = frame(0.0, 2048.0, [124.0, 1924.0], 250.0);
        let d = Detail {
            metres: 1800.0,
            grid_step: 0.138889,
            spawns: PerSide { north: vec![[0.1655, 0.0779], [0.7765, 0.079]], south: vec![[0.1871, 0.9574], [0.8072, 0.9517]] },
            top: PerSide {
                north: vec![RankedSquare { sq: "E4".into(), sp: 700.0, near: Some("on B".into()) }],
                south: vec![
                    RankedSquare { sq: "D4".into(), sp: 900.0, near: None },
                    RankedSquare { sq: "D3".into(), sp: 600.0, near: Some("west of B".into()) },
                ],
            },
            mean_sp: PerSide { north: 500.0, south: 450.0 },
        };
        // Friendly tank spawns from the Flanders battle: bottom of the map.
        let ours = [[0.776, 0.8957], [0.7648, 0.8981], [0.2249, 0.9024]];
        assert_eq!(side_of(&f, &d, &ours, None), Some("south"));
        assert_eq!(side_of(&f, &d, &[], Some([0.5, 0.06])), Some("north"));
        assert_eq!(side_of(&f, &d, &[], None), None);

        let facts = MapFacts { frame: f, zones: vec![], friendly_spawns: ours.to_vec(), me: None };
        let maps = site_maps();
        let flanders = maps.iter().find(|m| m.key == "flanders").unwrap();
        let v = view(flanders, &d, &facts);
        assert_eq!(v.side.as_deref(), Some("south"));
        assert_eq!(v.best.as_ref().unwrap().sq, "D4");
        assert_eq!(v.enemy_best.as_ref().unwrap().sq, "E4");
        assert_eq!(v.url, "https://thunderspots.com/#flanders/spots");
        // Top squares: yours (south) first, gain over that side's average.
        assert_eq!(v.teams.len(), 2);
        assert_eq!((v.teams[0].side.as_str(), v.teams[0].yours), ("south", Some(true)));
        assert_eq!(v.teams[0].spots.iter().map(|s| (s.rank, s.sq.as_str(), s.gain_pct)).collect::<Vec<_>>(), [(1, "D4", 100.0), (2, "D3", 33.0)]);
        assert_eq!((v.teams[1].side.as_str(), v.teams[1].yours), ("north", Some(false)));
        // Side unknown: both, North first, neither marked as yours.
        let blind = view(flanders, &d, &MapFacts { friendly_spawns: vec![], ..facts.clone() });
        assert_eq!(blind.teams.iter().map(|t| (t.side.as_str(), t.yours)).collect::<Vec<_>>(), [("north", None), ("south", None)]);
        // The zones' letters, back where the site has them.
        assert_eq!(v.zones.iter().map(|z| z.0.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        for (name, uv) in &v.zones {
            let (back, site) = (f.to_site(uv[0], uv[1], d.metres), flanders.zones[name]);
            assert!((back[0] - site[0]).abs() < 1e-9 && (back[1] - site[1]).abs() < 1e-9);
        }
        // Round trip between the two frames.
        let uv = v.best.unwrap().uv;
        let back = f.to_site(uv[0], uv[1], 1800.0);
        assert!((back[0] - 0.4919).abs() < 1e-9 && (back[1] - 0.4951).abs() < 1e-9);
    }
}

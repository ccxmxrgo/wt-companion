//! Your own per-map history: which map a battle was on, and where you were,
//! scored and died on it (from the recorder's position samples).
//!
//! The game never names the map, so a map is known by a key made from what it
//! does report: the map frame and grid from `/map_info.json` and where the
//! capture zones and airfields sit in `/map_obj.json`. Two maps with the same
//! frame (every 2 km map with a centred 1.8 km grid) still differ in their
//! zones. The map image is saved once per key so the heatmap shows terrain
//! with the game closed.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use wt_api::{MapInfo, MapObj};

/// The map frame, in the same shape as the live `MapView`, so the UI can draw
/// the grid of a saved map with the same code.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MapFrame {
    pub map_min: [f64; 2],
    pub map_max: [f64; 2],
    pub grid_zero: Option<[f64; 2]>,
    pub grid_steps: Option<[f64; 2]>,
    pub grid_size: Option<[f64; 2]>,
}

impl MapFrame {
    pub fn from_info(i: &MapInfo) -> Option<Self> {
        Some(Self { map_min: i.map_min?, map_max: i.map_max?, grid_zero: i.grid_zero, grid_steps: i.grid_steps, grid_size: i.grid_size })
    }

    /// The grid square ("D4") at a point of the map image (0..1), as the game names
    /// it. `None` outside the battle grid.
    pub fn square(&self, x: f64, y: f64) -> Option<String> {
        let steps = self.grid_steps.filter(|s| s[0] > 0.0 && s[1] > 0.0)?;
        let zero = self.grid_zero.unwrap_or([self.map_min[0], self.map_max[1]]);
        let east = self.map_min[0] + x * (self.map_max[0] - self.map_min[0]) - zero[0];
        let south = zero[1] - (self.map_max[1] - y * (self.map_max[1] - self.map_min[1]));
        let size = self.grid_size.unwrap_or([f64::MAX, f64::MAX]);
        if !(0.0..size[0]).contains(&east) || !(0.0..size[1]).contains(&south) {
            return None;
        }
        let (col, row) = ((east / steps[0]) as u8, (south / steps[1]) as u8);
        (row < 26).then(|| format!("{}{}", (b'A' + row) as char, col + 1))
    }
}

/// Fingerprint of a map picture. The same place in another game mode has other
/// zones, so another key, but the very same picture.
pub fn picture_id(bytes: &[u8]) -> Option<String> {
    // A placeholder tells nothing: real pictures are 150 KB and up.
    (bytes.len() > 20_000).then(|| format!("{:016x}", fnv1a(bytes)))
}

/// Which map the game is showing. Its own generation number is not enough: a ground
/// battle switches between the map you drive on and the one planes use, and the
/// number can stay the same (seen in real battles of 2026-12).
pub fn screen_id(info: &MapInfo) -> i64 {
    let text = format!("{:?} {:?} {:?} {:?} {:?} {:?}", info.map_generation, info.map_min, info.map_max, info.grid_zero, info.grid_steps, info.grid_size);
    // It goes to the pages as a JSON number.
    (fnv1a(text.as_bytes()) & 0xffff_ffff) as i64
}

/// The key for the map now on screen, or `None` until the game reports a map
/// frame and at least one zone or airfield.
pub fn map_key(info: &MapInfo, objs: &[MapObj]) -> Option<String> {
    let f = MapFrame::from_info(info)?;
    let mut marks: Vec<(i64, i64)> = objs
        .iter()
        .filter(|o| o.kind == "capture_zone" || o.kind == "airfield")
        .filter_map(|o| Some((o.x.or(o.sx)?, o.y.or(o.sy)?)))
        .map(|(x, y)| ((x * 100.0).round() as i64, (y * 100.0).round() as i64))
        .collect();
    if marks.is_empty() {
        return None;
    }
    marks.sort_unstable();
    marks.dedup();
    let m = |v: f64| v.round() as i64;
    let mut text = format!("{} {} {} {}", m(f.map_min[0]), m(f.map_min[1]), m(f.map_max[0]), m(f.map_max[1]));
    for v in [f.grid_zero, f.grid_steps, f.grid_size].into_iter().flatten() {
        text.push_str(&format!(" {} {}", m(v[0]), m(v[1])));
    }
    for (x, y) in marks {
        text.push_str(&format!(" {x},{y}"));
    }
    Some(format!("{:016x}", fnv1a(text.as_bytes())))
}

fn fnv1a(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf29ce484222325, |h, &c| (h ^ c as u64).wrapping_mul(0x100000001b3))
}

/// Keys are 16 hex digits; anything else is refused before it reaches a path.
pub fn valid_key(k: &str) -> bool {
    k.len() == 16 && k.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn maps_dir() -> PathBuf {
    crate::config::app_dir().join("maps")
}

pub fn image_path(key: &str) -> Option<PathBuf> {
    valid_key(key).then(|| maps_dir().join(format!("{key}.img")))
}

/// One place in your history: a map in every game mode you played it in.
#[derive(Debug, Clone, Serialize)]
pub struct MapSummary {
    pub key: String,
    /// The name you gave it, else ThunderSpots' when it recognised the map in one of
    /// your battles.
    pub name: Option<String>,
    /// The name is yours.
    pub named_by_you: bool,
    /// What you wrote down about it.
    pub note: String,
    /// Order the map was first seen in, for a stable "Map 3" when it has no name.
    pub number: i64,
    pub frame: MapFrame,
    pub battles: i64,
    pub minutes: f64,
    pub last_seen: String,
    pub has_image: bool,
    /// Battles marked won and lost.
    pub won: i64,
    pub lost: i64,
}

/// Something that happened to you more than once in one square.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SquareCount {
    pub sq: String,
    pub count: u32,
}

/// The squares with the most points, two or more in each, most first.
pub fn top_squares(frame: &MapFrame, points: &[[f64; 2]]) -> Vec<SquareCount> {
    let mut n = std::collections::BTreeMap::<String, u32>::new();
    for sq in points.iter().filter_map(|p| frame.square(p[0], p[1])) {
        *n.entry(sq).or_default() += 1;
    }
    let mut out: Vec<_> = n.into_iter().filter(|(_, c)| *c > 1).map(|(sq, count)| SquareCount { sq, count }).collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.sq.cmp(&b.sq)));
    out.truncate(3);
    out
}

/// Side of the heat grid: positions are counted in `HEAT_N × HEAT_N` cells over
/// the whole map image.
pub const HEAT_N: usize = 64;

#[derive(Debug, Clone, Serialize)]
pub struct Heat {
    pub map: MapSummary,
    /// Row-major counts of your position samples, `HEAT_N` per row.
    pub cells: Vec<u32>,
    pub n: usize,
    /// Where you were when you destroyed someone (map 0..1).
    pub kills: Vec<[f64; 2]>,
    /// Where you were when you were destroyed.
    pub deaths: Vec<[f64; 2]>,
    /// The squares where you scored and died most, in the grid of the asked key.
    pub best: Vec<SquareCount>,
    pub worst: Vec<SquareCount>,
}

pub fn heat_cells(points: impl Iterator<Item = (f64, f64)>) -> Vec<u32> {
    let mut cells = vec![0u32; HEAT_N * HEAT_N];
    for (x, y) in points {
        if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
            continue;
        }
        let (i, j) = ((x * HEAT_N as f64) as usize, (y * HEAT_N as f64) as usize);
        cells[j * HEAT_N + i] += 1;
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(zero: [f64; 2]) -> MapInfo {
        serde_json::from_value(serde_json::json!({
            "valid": true, "map_min": [0.0, 0.0], "map_max": [2048.0, 2048.0],
            "grid_zero": zero, "grid_steps": [250.0, 250.0], "grid_size": [1800.0, 1800.0]
        }))
        .unwrap()
    }

    fn zone(x: f64, y: f64) -> MapObj {
        serde_json::from_value(serde_json::json!({"type": "capture_zone", "icon": "capture_zone", "color": "#FFFFFF", "x": x, "y": y})).unwrap()
    }

    #[test]
    fn same_frame_different_zones_are_different_maps() {
        let i = info([124.0, 1924.0]);
        let a = map_key(&i, &[zone(0.3, 0.34), zone(0.5, 0.5)]).unwrap();
        let b = map_key(&i, &[zone(0.31, 0.6), zone(0.5, 0.5)]).unwrap();
        assert_ne!(a, b);
        assert!(valid_key(&a));
    }

    #[test]
    fn key_ignores_order_and_jitter_and_needs_a_zone() {
        let i = info([124.0, 1924.0]);
        let a = map_key(&i, &[zone(0.3, 0.34), zone(0.5, 0.5)]).unwrap();
        let b = map_key(&i, &[zone(0.5001, 0.4999), zone(0.3001, 0.3402)]).unwrap();
        assert_eq!(a, b);
        assert_eq!(map_key(&i, &[]), None);
        assert_ne!(map_key(&info([0.0, 2048.0]), &[zone(0.3, 0.34), zone(0.5, 0.5)]).unwrap(), a);
    }

    #[test]
    fn names_the_grid_squares() {
        // Real Cargo Port frame: a 4096 m picture with an 1800 m grid in it.
        let f = MapFrame { map_min: [-2048.0; 2], map_max: [2048.0; 2], grid_zero: Some([-592.95, 894.55]), grid_steps: Some([250.0; 2]), grid_size: Some([1800.0; 2]) };
        let at = |east: f64, south: f64| f.square((east - 592.95 + 2048.0) / 4096.0, (2048.0 - 894.55 + south) / 4096.0);
        assert_eq!(at(1.0, 1.0).as_deref(), Some("A1"));
        assert_eq!(at(760.0, 870.0).as_deref(), Some("D4"));
        assert_eq!(at(1799.0, 10.0).as_deref(), Some("A8"));
        assert_eq!(at(-5.0, 10.0), None);
        assert_eq!(at(10.0, 1801.0), None);
        let p = |e: f64, s: f64| [(e - 592.95 + 2048.0) / 4096.0, (2048.0 - 894.55 + s) / 4096.0];
        let top = top_squares(&f, &[p(10.0, 10.0), p(760.0, 870.0), p(770.0, 880.0), p(-50.0, 0.0)]);
        assert_eq!(top, [SquareCount { sq: "D4".into(), count: 2 }]);
    }

    #[test]
    fn keys_cannot_escape_the_folder() {
        assert!(!valid_key("../../etc/passwd"));
        assert!(!valid_key("ABCDEF0123456789"));
        assert!(image_path("0123456789abcdef").is_some());
    }

    #[test]
    fn heat_counts_cells_and_drops_off_map_points() {
        let c = heat_cells([(0.0, 0.0), (0.999, 0.999), (1.2, 0.5), (0.5, 0.5)].into_iter());
        assert_eq!(c.iter().sum::<u32>(), 3);
        assert_eq!(c[0], 1);
        assert_eq!(c[HEAT_N * HEAT_N - 1], 1);
    }
}

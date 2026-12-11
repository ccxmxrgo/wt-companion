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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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

/// One map in your history.
#[derive(Debug, Clone, Serialize)]
pub struct MapSummary {
    pub key: String,
    /// ThunderSpots' name when it recognised the map in one of your battles.
    pub name: Option<String>,
    /// Order the map was first seen in, for a stable "Map 3" when it has no name.
    pub number: i64,
    pub frame: MapFrame,
    pub battles: i64,
    pub minutes: f64,
    pub last_seen: String,
    pub has_image: bool,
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

//! Test-flight analyzer: while "test mode" is on, measure a plane's top speed and
//! sustained climb per altitude band, best turn time, longest WEP stint and
//! time-to-altitude, and merge the results into a per-vehicle performance table.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::flight::FlightInfo;

pub const BAND_M: f64 = 500.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Band {
    pub alt_m: f64,
    pub max_tas_kmh: Option<f64>,
    pub best_climb_ms: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Perf {
    pub bands: BTreeMap<i64, Band>,
    pub top_speed_kmh: Option<f64>,
    pub top_speed_alt_m: Option<f64>,
    pub best_turn_time_s: Option<f64>,
    pub wep_longest_s: Option<f64>,
    /// Seconds from start (below 300 m) to reach each 1000 m mark.
    pub time_to_alt_s: BTreeMap<i64, f64>,
    /// Coolant and oil temperature at which the game itself said "Water
    /// overheated" / "Oil overheated" in this aircraft (lowest seen). Learned in
    /// any flight, so the alerts match the real engine instead of a default.
    #[serde(default)]
    pub water_overheat_c: Option<f64>,
    #[serde(default)]
    pub oil_overheat_c: Option<f64>,
    /// Best steady climb per altitude band and IAS, from every flight
    /// (see [`crate::climb`]).
    #[serde(default)]
    pub climb: crate::climb::ClimbMap,
}

fn max_opt(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}
fn min_opt(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

impl Perf {
    /// Merge another session into this one, keeping the best values.
    pub fn merge(&mut self, o: &Perf) {
        for (k, b) in &o.bands {
            let e = self.bands.entry(*k).or_insert_with(|| Band { alt_m: b.alt_m, ..Default::default() });
            e.max_tas_kmh = max_opt(e.max_tas_kmh, b.max_tas_kmh);
            e.best_climb_ms = max_opt(e.best_climb_ms, b.best_climb_ms);
        }
        if o.top_speed_kmh > self.top_speed_kmh {
            self.top_speed_kmh = o.top_speed_kmh;
            self.top_speed_alt_m = o.top_speed_alt_m;
        }
        self.best_turn_time_s = min_opt(self.best_turn_time_s, o.best_turn_time_s);
        self.wep_longest_s = max_opt(self.wep_longest_s, o.wep_longest_s);
        self.water_overheat_c = min_opt(self.water_overheat_c, o.water_overheat_c);
        self.oil_overheat_c = min_opt(self.oil_overheat_c, o.oil_overheat_c);
        crate::climb::merge(&mut self.climb, &o.climb);
        for (k, v) in &o.time_to_alt_s {
            let e = self.time_to_alt_s.entry(*k).or_insert(*v);
            *e = e.min(*v);
        }
    }
}

#[derive(Debug, Default)]
pub struct TestFlight {
    pub perf: Perf,
    vy_window: VecDeque<(f64, f64)>,
    climb_start: Option<f64>,
    wep_prev: f64,
}

impl TestFlight {
    pub fn update(&mut self, t: f64, f: &FlightInfo) {
        let (Some(alt), Some(tas)) = (f.alt_m, f.tas_kmh) else { return };
        let key = (alt / BAND_M).floor() as i64;
        let band = self
            .perf
            .bands
            .entry(key)
            .or_insert_with(|| Band { alt_m: key as f64 * BAND_M, ..Default::default() });

        // Top speed only counts in level-ish flight (not a dive).
        if f.vy_ms.map(|v| v > -3.0).unwrap_or(true) {
            band.max_tas_kmh = max_opt(band.max_tas_kmh, Some(tas));
            if Some(tas) > self.perf.top_speed_kmh {
                self.perf.top_speed_kmh = Some(tas);
                self.perf.top_speed_alt_m = Some(alt);
            }
        }

        // Sustained climb: average Vy over the last 3 s.
        if let Some(vy) = f.vy_ms {
            self.vy_window.push_back((t, vy));
            while self.vy_window.front().map(|(t0, _)| t - t0 > 3.0).unwrap_or(false) {
                self.vy_window.pop_front();
            }
            if self.vy_window.len() >= 3 && t - self.vy_window[0].0 >= 2.5 {
                let avg = self.vy_window.iter().map(|x| x.1).sum::<f64>() / self.vy_window.len() as f64;
                band.best_climb_ms = max_opt(band.best_climb_ms, Some(avg));
            }
        }

        if let Some(tt) = f.turn_time_s {
            if tt > 8.0 {
                self.perf.best_turn_time_s = min_opt(self.perf.best_turn_time_s, Some(tt));
            }
        }

        // Longest continuous WEP stint (recorded when it ends, and live).
        if f.wep_active {
            self.wep_prev = f.wep_elapsed_s;
            self.perf.wep_longest_s = max_opt(self.perf.wep_longest_s, Some(f.wep_elapsed_s));
        }

        // Time to altitude from the moment we're climbing out below 300 m.
        if alt < 300.0 {
            self.climb_start = Some(t);
        } else if let Some(s) = self.climb_start {
            let mark = (alt / 1000.0).floor() as i64 * 1000;
            if mark >= 1000 && !self.perf.time_to_alt_s.contains_key(&mark) {
                self.perf.time_to_alt_s.insert(mark, t - s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_bands_and_time_to_alt() {
        let mut tf = TestFlight::default();
        for k in 0..200 {
            let t = k as f64;
            let f = FlightInfo {
                alt_m: Some(100.0 + t * 15.0),
                tas_kmh: Some(400.0 + t),
                vy_ms: Some(15.0),
                wep_active: k < 120,
                wep_elapsed_s: if k < 120 { t } else { 0.0 },
                ..Default::default()
            };
            tf.update(t, &f);
        }
        assert!(tf.perf.bands.len() > 5);
        assert_eq!(tf.perf.wep_longest_s, Some(119.0));
        // from 100 m at 15 m/s; start resets until alt >= 300 (t≈13.3) → 1000 m at t=60
        let t1000 = tf.perf.time_to_alt_s[&1000];
        assert!((t1000 - (60.0 - 13.0)).abs() < 1.5, "{t1000}");
        let b = &tf.perf.bands[&2];
        assert!((b.best_climb_ms.unwrap() - 15.0).abs() < 1e-6);
    }
}

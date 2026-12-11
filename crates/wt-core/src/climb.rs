//! Best climb speed per aircraft, learned from your own flights (battles, test
//! flights, test drives). No datamine: every steady full-power climb you fly is
//! timed, and for each 1000 m band we keep the best climb rate seen at each
//! indicated airspeed. The speed with the best rate is the one to climb at.

use std::collections::{BTreeMap, VecDeque};

use serde::Serialize;

use crate::flight::FlightInfo;

/// Altitude band height (m). Climb speed changes slowly with height.
pub const BAND_M: f64 = 1000.0;
/// IAS bucket width (km/h).
pub const BUCKET_KMH: f64 = 10.0;
/// A climb counts once it has held steady this long (s).
const WINDOW_S: f64 = 8.0;
/// Full power: military or WEP.
const MIN_THROTTLE: f64 = 95.0;
/// Steady means the IAS stayed within this spread over the window (km/h), so
/// the climb isn't a zoom paid for with speed.
const MAX_IAS_SPREAD: f64 = 15.0;
/// Straight-ish: a climbing turn is not a best climb.
const MAX_TURN_DPS: f64 = 4.0;
const MIN_CLIMB_MS: f64 = 2.0;
/// Off by more than this while climbing at full power, the hint speaks up.
const HINT_KMH: f64 = 15.0;

/// band (km) → IAS bucket (km/h) → best steady climb (m/s).
pub type ClimbMap = BTreeMap<i64, BTreeMap<i64, f64>>;

/// Keep the best of both.
pub fn merge(into: &mut ClimbMap, o: &ClimbMap) {
    for (band, row) in o {
        let e = into.entry(*band).or_default();
        for (ias, c) in row {
            let v = e.entry(*ias).or_insert(*c);
            *v = v.max(*c);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    t: f64,
    /// Energy height (h + v²/2g): its rate is the climb you'd get holding speed,
    /// so a few km/h lost or gained in the window doesn't pass for climb.
    e: f64,
    alt: f64,
    ias: f64,
}

#[derive(Debug, Default)]
pub struct ClimbLearner {
    win: VecDeque<Sample>,
    /// What this flight has found so far.
    pub found: ClimbMap,
}

impl ClimbLearner {
    /// Feed one tick; true when it found a better climb somewhere.
    pub fn update(&mut self, t: f64, f: &FlightInfo) -> bool {
        let steady = f.throttle_pct.is_some_and(|p| p >= MIN_THROTTLE)
            && f.vy_ms.is_some_and(|v| v >= MIN_CLIMB_MS)
            && f.turn_rate_dps.is_none_or(|r| r <= MAX_TURN_DPS);
        let (Some(alt), Some(ias), true) = (f.alt_m, f.ias_kmh, steady) else {
            self.win.clear();
            return false;
        };
        // A gap (loading screen, death) breaks the climb.
        if self.win.back().is_some_and(|s| t - s.t > 2.0 || t < s.t) {
            self.win.clear();
        }
        self.win.push_back(Sample { t, e: f.energy_height_m.unwrap_or(alt), alt, ias });
        while self.win.front().is_some_and(|s| t - s.t > WINDOW_S) {
            self.win.pop_front();
        }
        let (first, last) = (self.win[0], *self.win.back().unwrap());
        let span = last.t - first.t;
        if span < WINDOW_S * 0.9 {
            return false;
        }
        let (lo, hi) = self.win.iter().fold((f64::MAX, f64::MIN), |(lo, hi), s| (lo.min(s.ias), hi.max(s.ias)));
        if hi - lo > MAX_IAS_SPREAD {
            return false;
        }
        let climb = (last.e - first.e) / span;
        // Jets climb well past 100 m/s; beyond 150 it's a glitch.
        if !(MIN_CLIMB_MS..150.0).contains(&climb) {
            return false;
        }
        let ias_avg = self.win.iter().map(|s| s.ias).sum::<f64>() / self.win.len() as f64;
        let band = ((first.alt + last.alt) / 2.0 / BAND_M).floor() as i64;
        let bucket = ((ias_avg / BUCKET_KMH).round() * BUCKET_KMH) as i64;
        let e = self.found.entry(band).or_default().entry(bucket).or_insert(0.0);
        if climb > *e + 0.05 {
            *e = climb;
            true
        } else {
            false
        }
    }
}

/// What to show: the speed to climb at here, and how sure we are.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ClimbAdvice {
    /// IAS with the best climb measured around this altitude.
    pub ias_kmh: f64,
    /// The climb rate measured at that speed (m/s).
    pub climb_ms: f64,
    /// Both slower and faster speeds were tried and climbed worse, so this is a
    /// real peak, not just the only speed you have flown.
    pub sure: bool,
    /// While climbing at full power: "faster" or "slower" when you are more than
    /// 15 km/h off, "hold" when on it.
    pub hint: Option<&'static str>,
}

/// The advice for this altitude: its own band, else the nearest band with data
/// within one band of it.
pub fn advice(map: &ClimbMap, f: &FlightInfo) -> Option<ClimbAdvice> {
    let alt = f.alt_m?;
    let band = (alt / BAND_M).floor() as i64;
    let row = [band, band - 1, band + 1].into_iter().find_map(|b| map.get(&b).filter(|r| !r.is_empty()))?;
    let (&best, &climb) = row.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
    let tried = |lo: i64, hi: i64| row.keys().any(|k| (lo..=hi).contains(k));
    let sure = row.len() >= 3 && tried(best - 50, best - 10) && tried(best + 10, best + 50);
    let climbing = f.throttle_pct.is_some_and(|p| p >= MIN_THROTTLE) && f.vy_ms.is_some_and(|v| v >= MIN_CLIMB_MS);
    let hint = match (climbing, f.ias_kmh) {
        (true, Some(ias)) if ias < best as f64 - HINT_KMH => Some("faster"),
        (true, Some(ias)) if ias > best as f64 + HINT_KMH => Some("slower"),
        (true, Some(_)) => Some("hold"),
        _ => None,
    };
    Some(ClimbAdvice { ias_kmh: best as f64, climb_ms: climb, sure, hint })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fi(alt: f64, ias: f64, vy: f64, thr: f64) -> FlightInfo {
        FlightInfo { alt_m: Some(alt), ias_kmh: Some(ias), vy_ms: Some(vy), throttle_pct: Some(thr), ..Default::default() }
    }

    /// Climb `secs` at a steady IAS with the given rate, starting at `alt`.
    fn climb(l: &mut ClimbLearner, t0: f64, alt: f64, ias: f64, rate: f64, secs: f64) -> f64 {
        let mut t = t0;
        while t < t0 + secs {
            l.update(t, &fi(alt + (t - t0) * rate, ias, rate, 100.0));
            t += 0.2;
        }
        t + 5.0
    }

    #[test]
    fn finds_the_peak_and_ignores_zooms() {
        let mut l = ClimbLearner::default();
        let mut t = 0.0;
        // Three steady climbs around 2 km: 220 → 16 m/s, 250 → 20 m/s, 290 → 17 m/s.
        t = climb(&mut l, t, 2000.0, 220.0, 16.0, 12.0);
        t = climb(&mut l, t, 2200.0, 250.0, 20.0, 12.0);
        t = climb(&mut l, t, 2400.0, 290.0, 17.0, 12.0);
        // A zoom: 40 m/s while bleeding 400 → 250 km/h. Not steady, not counted.
        for k in 0..60 {
            let tt = t + k as f64 * 0.2;
            l.update(tt, &fi(2600.0 + k as f64 * 8.0, 400.0 - k as f64 * 2.5, 40.0, 100.0));
        }
        let row = &l.found[&2];
        assert_eq!(row.len(), 3, "{row:?}");
        assert!((row[&250] - 20.0).abs() < 0.3);
        let mut f = fi(2500.0, 230.0, 15.0, 100.0);
        let a = advice(&l.found, &f).unwrap();
        assert_eq!(a.ias_kmh, 250.0);
        assert!(a.sure);
        assert_eq!(a.hint, Some("faster"));
        f.ias_kmh = Some(255.0);
        assert_eq!(advice(&l.found, &f).unwrap().hint, Some("hold"));
        f.throttle_pct = Some(60.0);
        assert_eq!(advice(&l.found, &f).unwrap().hint, None);
        // Only one speed flown: a guess, not sure.
        let mut one = ClimbLearner::default();
        climb(&mut one, 0.0, 1200.0, 240.0, 18.0, 12.0);
        let a = advice(&one.found, &fi(1500.0, 240.0, 0.0, 50.0)).unwrap();
        assert!(!a.sure);
        // 4.5 km: the nearest band with data (2 km) is two bands away, so nothing.
        assert!(advice(&l.found, &fi(4500.0, 250.0, 0.0, 50.0)).is_none());
    }

    #[test]
    fn short_or_part_throttle_climbs_dont_count() {
        let mut l = ClimbLearner::default();
        climb(&mut l, 0.0, 1000.0, 260.0, 15.0, 5.0);
        let mut t = 100.0;
        while t < 115.0 {
            l.update(t, &fi(1000.0 + (t - 100.0) * 10.0, 260.0, 10.0, 80.0));
            t += 0.2;
        }
        assert!(l.found.is_empty());
    }

    #[test]
    fn merge_keeps_the_best() {
        let mut a: ClimbMap = [(2, [(250, 18.0)].into())].into();
        let b: ClimbMap = [(2, [(250, 20.0), (260, 19.0)].into())].into();
        merge(&mut a, &b);
        assert_eq!(a[&2][&250], 20.0);
        assert_eq!(a[&2][&260], 19.0);
    }
}

//! Your tank's condition: what `/indicators` says about fire, repairs, broken
//! parts, the crew and the rounds within the loader's reach. All of it is about
//! your own vehicle; the game reports nothing like it for anyone else.

use serde::Serialize;
use wt_api::Indicators;

use crate::flight::{Alert, Level};

/// After a vehicle change the game keeps showing the last vehicle's round count
/// for a while (3 s to 17 s in real battles). A count that never moves is taken
/// at its word after this long.
const COUNT_SETTLES_S: f64 = 25.0;
/// Biggest drop between two reads that can still be firing: a rotary gun at
/// 3000 rounds a minute spends ten in 200 ms.
const MAX_FIRED: i64 = 12;
/// Racks smaller than this are never "running low".
const SMALL_RACK: i64 = 5;
/// The damage of the tank you just lost can stay up for a few seconds into the next
/// one (1 s to 5 s in real battles).
const DAMAGE_SETTLES_S: f64 = 6.0;
/// Out of a tank for this long means you lost it, even when the next is the same.
const NEW_LIFE_S: f64 = 2.0;
/// How long the low-rounds alert stays up. The number itself stays on the page.
const LOW_ALERT_S: f64 = 8.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub name: &'static str,
    /// Out of action, not just damaged.
    pub dead: bool,
}

/// Someone else is taking over a crew position.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CrewSwap {
    pub role: &'static str,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TankInfo {
    pub speed_kmh: Option<f64>,
    pub rpm: Option<f64>,
    pub crew_total: Option<f64>,
    pub crew_current: Option<f64>,
    /// Rounds in the first stage, and the most this vehicle has shown.
    pub ready: Option<i64>,
    pub ready_max: Option<i64>,
    pub burning: bool,
    /// Seconds until the repair is done, while one runs.
    pub repair_s: Option<f64>,
    pub broken: Vec<Part>,
    pub crew_swap: Option<CrewSwap>,
    /// Knocked out: one crew member or none left.
    pub out: bool,
}

/// What each `/indicators` key says when it is on. The game spells the breech
/// both ways.
const PARTS: [(&str, &str, bool); 13] = [
    ("barrel_dead", "Gun barrel", true),
    ("barrel_damaged", "Gun barrel", false),
    ("breach_dead", "Breech", true),
    ("breech_damaged", "Breech", false),
    ("engine_dead", "Engine", true),
    ("engine_broken", "Engine", false),
    ("transmission_broken", "Transmission", true),
    ("track_broken", "Track", true),
    ("h_drive_dead", "Turret drive", true),
    ("h_drive_broken", "Turret drive", false),
    ("v_drive_dead", "Gun elevation", true),
    ("v_drive_broken", "Gun elevation", false),
    ("turret_dead", "Turret", true),
];

#[derive(Debug, Default)]
pub struct TankTracker {
    vehicle: String,
    /// The count this vehicle started with and when, until it is known to be its own.
    pending: Option<(i64, f64)>,
    ready: Option<i64>,
    max: i64,
    low_since: Option<f64>,
    /// Since when you have been out of it, while you are.
    away: Option<f64>,
    /// What the last tank looked like when you left it.
    wreck: Option<(Wreck, f64)>,
    now: Wreck,
    pub info: TankInfo,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Wreck {
    broken: Vec<Part>,
    burning: bool,
    crew: Option<i64>,
}

impl TankTracker {
    /// `t`: any clock in seconds.
    pub fn update(&mut self, t: f64, ind: &Indicators) {
        let on = |k: &str| ind.0.num(k).is_some_and(|v| v > 0.0);
        let vehicle = ind.vehicle_type().unwrap_or_default();
        let respawned = self.away.take().is_some_and(|since| t - since >= NEW_LIFE_S);
        if vehicle != self.vehicle || respawned {
            let wreck = (!self.vehicle.is_empty()).then(|| (std::mem::take(&mut self.now), t));
            *self = Self { vehicle: vehicle.to_string(), wreck, ..Default::default() };
        }
        self.count(t, ind.0.num("first_stage_ammo").filter(|v| *v >= 0.0).map(|v| v.round() as i64));

        let mut broken: Vec<Part> = vec![];
        for (key, name, dead) in PARTS {
            if on(key) && !broken.iter().any(|p| p.name == name) {
                broken.push(Part { name, dead });
            }
        }
        let (total, left) = (ind.crew_total(), ind.crew_current());
        self.now = Wreck { broken: broken.clone(), burning: on("burns"), crew: left.map(|c| c.round() as i64) };
        if self.wreck.as_ref().is_some_and(|(w, since)| *w != self.now || t - since > DAMAGE_SETTLES_S) {
            self.wreck = None;
        }
        // Still the last tank's damage: this one is as good as new until it says otherwise.
        let settled = self.wreck.is_none() || (broken.is_empty() && !on("burns") && left == total);
        if !settled {
            self.info = TankInfo { speed_kmh: ind.speed(), rpm: ind.rpm(), ready: self.ready, ready_max: self.ready.map(|_| self.max), ..Default::default() };
            return;
        }
        let swap = |key: &str, role| ind.0.num(key).filter(|s| *s > 0.0).map(|seconds| CrewSwap { role, seconds });
        self.info = TankInfo {
            speed_kmh: ind.speed(),
            rpm: ind.rpm(),
            crew_total: total,
            crew_current: left,
            ready: self.ready,
            ready_max: self.ready.map(|_| self.max),
            burning: on("burns"),
            repair_s: ind.0.num("repair_time").filter(|s| *s > 0.0 && (on("is_repairing") || on("is_repairing_auto"))),
            broken,
            crew_swap: swap("gunner_time_to_take_place", "gunner").or_else(|| swap("driver_time_to_take_place", "driver")),
            out: total.is_some_and(|t| t >= 2.0) && left.is_some_and(|l| l <= 1.0),
        };
    }

    /// No tank of yours to read: dead, choosing the next one, or flying.
    pub fn away(&mut self, t: f64) {
        self.away.get_or_insert(t);
    }

    fn count(&mut self, t: f64, now: Option<i64>) {
        let Some(n) = now else {
            self.ready = None;
            return;
        };
        if self.ready.is_none() && self.max == 0 {
            let (first, since) = *self.pending.get_or_insert((n, t));
            if n == first && t - since < COUNT_SETTLES_S {
                return;
            }
            // Its first change is either a shot, or the new vehicle's own count.
            self.max = if (0..=MAX_FIRED).contains(&(first - n)) { first } else { n };
        }
        self.max = self.max.max(n);
        self.ready = Some(n);
        let low = if self.max < SMALL_RACK { 0 } else { (self.max / 5).max(1) };
        if self.max >= SMALL_RACK && n <= low {
            self.low_since.get_or_insert(t);
        } else if n > low + low / 2 {
            // Well clear of the line, so a belt that hovers around it doesn't nag.
            self.low_since = None;
        }
    }

    pub fn alerts(&self, t: f64) -> Vec<Alert> {
        let mut out = vec![];
        if self.info.out {
            return out;
        }
        if self.info.burning {
            out.push(Alert { level: Level::Critical, code: "fire", text: "On fire: put it out".into() });
        }
        if let (Some(n), Some(since)) = (self.ready, self.low_since) {
            if t - since < LOW_ALERT_S {
                let text = match n {
                    0 => "Ready ammo empty: slow reloads until it refills".to_string(),
                    1 => "Last ready round".to_string(),
                    n => format!("Ready ammo low: {n} rounds left"),
                };
                out.push(Alert { level: Level::Warn, code: "rounds", text });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn ind(v: Value) -> Indicators {
        serde_json::from_value(v).unwrap()
    }
    fn rounds(vehicle: &str, n: f64) -> Indicators {
        ind(json!({"valid": true, "army": "tank", "type": vehicle, "first_stage_ammo": n, "crew_total": 3, "crew_current": 3}))
    }

    #[test]
    fn the_last_vehicles_rounds_are_not_this_ones() {
        // Real battle of 2026-12-25: a Puma with 179 rounds left is lost, and the
        // Leopard spawned next shows 179 for three seconds before its own 15.
        let mut k = TankTracker::default();
        k.update(0.0, &rounds("puma", 15.0));
        assert_eq!(k.info.ready, None);
        k.update(17.0, &rounds("puma", 200.0));
        k.update(18.0, &rounds("puma", 179.0));
        assert_eq!((k.info.ready, k.info.ready_max), (Some(179), Some(200)));
        k.update(30.0, &rounds("leopard", 179.0));
        assert_eq!(k.info.ready, None);
        k.update(33.0, &rounds("leopard", 15.0));
        assert_eq!((k.info.ready, k.info.ready_max), (Some(15), Some(15)));
        assert!(k.alerts(33.0).is_empty());
        k.update(40.0, &rounds("leopard", 14.0));
        assert_eq!((k.info.ready, k.info.ready_max), (Some(14), Some(15)));
    }

    #[test]
    fn a_count_that_starts_right_is_kept() {
        let mut k = TankTracker::default();
        k.update(0.0, &rounds("m1", 18.0));
        k.update(9.0, &rounds("m1", 17.0));
        assert_eq!((k.info.ready, k.info.ready_max), (Some(17), Some(18)));
        let mut quiet = TankTracker::default();
        quiet.update(0.0, &rounds("m1", 18.0));
        quiet.update(26.0, &rounds("m1", 18.0));
        assert_eq!((quiet.info.ready, quiet.info.ready_max), (Some(18), Some(18)));
    }

    #[test]
    fn low_rounds_are_said_once() {
        let mut k = TankTracker::default();
        k.update(0.0, &rounds("m1", 15.0));
        k.update(1.0, &rounds("m1", 14.0));
        assert!(k.alerts(1.0).is_empty());
        k.update(50.0, &rounds("m1", 3.0));
        assert_eq!(k.alerts(50.0)[0].text, "Ready ammo low: 3 rounds left");
        k.update(55.0, &rounds("m1", 4.0));
        k.update(60.0, &rounds("m1", 3.0));
        assert!(k.alerts(60.0).is_empty(), "hovering around the line must not nag");
        k.update(80.0, &rounds("m1", 9.0));
        k.update(120.0, &rounds("m1", 0.0));
        assert_eq!(k.alerts(120.0)[0].text, "Ready ammo empty: slow reloads until it refills");
        // A two-round rack is always low: nothing to say.
        let mut small = TankTracker::default();
        small.update(0.0, &rounds("tow", 2.0));
        small.update(1.0, &rounds("tow", 1.0));
        assert!(small.alerts(1.0).is_empty());
    }

    #[test]
    fn the_last_tanks_damage_is_not_this_ones() {
        // Real battle of 2026-12-25: the new Leopard said "Gun barrel out" for three seconds.
        let tank = |v: &str, crew: f64, barrel: f64| ind(json!({"valid": true, "army": "tank", "type": v, "crew_total": 3.0, "crew_current": crew, "barrel_dead": barrel}));
        let mut k = TankTracker::default();
        k.update(0.0, &tank("puma", 2.0, 1.0));
        assert_eq!((k.info.broken.len(), k.info.crew_current), (1, Some(2.0)));
        for (t, crew, barrel, shown) in [(20.0, 2.0, 1.0, 0), (22.0, 2.0, 1.0, 0), (23.0, 3.0, 0.0, 0), (24.0, 2.0, 1.0, 1)] {
            k.update(t, &tank("leopard", crew, barrel));
            assert_eq!(k.info.broken.len(), shown, "{t}");
        }
        // The same tank again after a while without one, truly damaged at once.
        k.away(25.0);
        k.away(39.0);
        k.update(40.0, &tank("leopard", 2.0, 1.0));
        assert!(k.info.broken.is_empty() && k.info.crew_current.is_none());
        k.update(41.5, &tank("leopard", 2.0, 1.0));
        k.update(43.0, &tank("leopard", 2.0, 1.0));
        k.update(44.5, &tank("leopard", 2.0, 1.0));
        k.update(46.5, &tank("leopard", 2.0, 1.0));
        assert_eq!(k.info.broken.len(), 1, "damage that stays is this tank's own");
    }

    #[test]
    fn reads_damage_repairs_and_the_crew() {
        let mut k = TankTracker::default();
        k.update(0.0, &ind(json!({"valid": true, "army": "tank", "type": "a", "crew_total": 4.0, "crew_current": 3.0, "burns": 1.0,
            "barrel_damaged": 1.0, "breach_dead": 1.0, "track_broken": 1.0, "is_repairing": 1.0, "repair_time": 28.4,
            "driver_state": 2.0, "driver_time_to_take_place": 11.6, "first_stage_ammo": -1.0})));
        let i = &k.info;
        assert_eq!(i.broken, vec![
            Part { name: "Gun barrel", dead: false },
            Part { name: "Breech", dead: true },
            Part { name: "Track", dead: true },
        ]);
        assert_eq!((i.repair_s, i.ready, i.out), (Some(28.4), None, false));
        assert_eq!(i.crew_swap, Some(CrewSwap { role: "driver", seconds: 11.6 }));
        assert_eq!(k.alerts(0.0)[0].code, "fire");
        // Knocked out: the wreck still burns, but there is nothing left to do.
        k.update(1.0, &ind(json!({"valid": true, "army": "tank", "type": "a", "crew_total": 4.0, "crew_current": 1.0, "burns": 1.0})));
        assert!(k.info.out && k.alerts(1.0).is_empty());
    }
}

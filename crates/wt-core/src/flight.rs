//! Derived flight values: energy height, turn rate, WEP timer, fuel and
//! time-to-base, plus the alert rules built on them.

use std::collections::VecDeque;

use serde::Serialize;
use wt_api::{Indicators, MapInfo, MapObj, Side, State};

use crate::config::AlertConfig;

const G: f64 = 9.80665;

#[derive(Debug, Clone, Default, Serialize)]
pub struct FlightInfo {
    pub tas_kmh: Option<f64>,
    pub ias_kmh: Option<f64>,
    pub alt_m: Option<f64>,
    pub vy_ms: Option<f64>,
    pub ny: Option<f64>,
    pub mach: Option<f64>,
    pub aoa_deg: Option<f64>,
    /// Specific energy expressed as an altitude: h + v²/2g.
    pub energy_height_m: Option<f64>,
    /// Rate of change of energy height (m/s) — positive means gaining energy.
    pub energy_rate_ms: Option<f64>,
    pub turn_rate_dps: Option<f64>,
    pub turn_time_s: Option<f64>,
    pub throttle_pct: Option<f64>,
    pub wep_active: bool,
    pub wep_elapsed_s: f64,
    pub wep_total_s: f64,
    pub wep_limit_s: Option<f64>,
    pub water_c: Option<f64>,
    pub oil_c: Option<f64>,
    /// The most closed radiator, in percent (one per engine).
    pub radiator_pct: Option<f64>,
    /// `None`: this engine has no temperature limit.
    pub water_warn_c: Option<f64>,
    pub oil_warn_c: Option<f64>,
    pub fuel_kg: Option<f64>,
    pub fuel_max_kg: Option<f64>,
    pub fuel_burn_kg_min: Option<f64>,
    pub fuel_minutes: Option<f64>,
    pub base_distance_km: Option<f64>,
    pub time_to_base_min: Option<f64>,
    /// Best climb speed here, learned from your own flights in this aircraft.
    pub climb: Option<crate::climb::ClimbAdvice>,
    /// A helicopter: energy and climb speed say nothing about how to fly it.
    pub heli: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
pub struct Alert {
    pub level: Level,
    pub code: &'static str,
    pub text: String,
}

/// Above this heading change rate a sample is treated as a discontinuity.
const MAX_TURN_DPS: f64 = 150.0;
/// Samples further apart than this can't give a meaningful turn rate.
const MAX_TURN_GAP_S: f64 = 2.0;
/// Below this the radiator counts as shut for the overheat hint.
const RADIATOR_OPEN_PCT: f64 = 50.0;
/// Heat is only worth red while it still climbs: this much over [`HEAT_TREND_S`].
const HEAT_RISE_C: f64 = 1.0;
const HEAT_TREND_S: f64 = 10.0;
/// This close to the limit, and climbing, is worth a word.
const HEAT_NEAR_C: f64 = 5.0;
/// Slower than this you are parked or wrecked.
const PARKED_KMH: f64 = 30.0;
/// The burn rate comes from the last minute and a half of flying.
const BURN_WINDOW_S: f64 = 90.0;
/// The game gives fuel in whole kilograms for some aircraft, so a drop this small
/// can come in one read.
const FUEL_STEP_KG: f64 = 1.01;

/// Exponential moving average with a time constant.
#[derive(Debug, Clone, Default)]
struct Ema {
    v: Option<f64>,
}

impl Ema {
    fn push(&mut self, x: f64, dt: f64, tau: f64) -> f64 {
        let a = (dt / (tau + dt)).clamp(0.0, 1.0);
        let n = match self.v {
            Some(v) => v + a * (x - v),
            None => x,
        };
        self.v = Some(n);
        n
    }
}

/// How fast the engine drinks, from the moments the fuel reading went down. A Bf 109
/// burns 4 kg a minute and the game counts whole kilograms, so the rate is what was
/// burned between the first drop and the last, never one drop over one read.
#[derive(Debug, Default)]
struct Burn {
    /// When, and how much.
    drops: VecDeque<(f64, f64)>,
}

impl Burn {
    fn add(&mut self, t: f64, used: f64) {
        self.drops.push_back((t, used));
    }

    /// kg/min; `None` until three drops over ten seconds.
    fn rate(&mut self, t: f64) -> Option<f64> {
        while self.drops.front().is_some_and(|(at, _)| t - at > BURN_WINDOW_S) {
            self.drops.pop_front();
        }
        let ((first, _), (last, _)) = (*self.drops.front()?, *self.drops.back()?);
        let span = last - first;
        if self.drops.len() < 3 || span < 10.0 {
            return None;
        }
        let burned: f64 = self.drops.iter().skip(1).map(|d| d.1).sum();
        // Throttled back: the next drop is overdue, so the rate is lower by now.
        let step = span / (self.drops.len() - 1) as f64;
        Some(burned / (last.max(t - step) - first) * 60.0)
    }
}

/// Over the limit and still climbing, over it and holding, or about to get there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Heat {
    Near,
    Over,
    Climbing,
}

#[derive(Debug, Default)]
pub struct FlightTracker {
    last_t: Option<f64>,
    last_heading: Option<f64>,
    last_energy: Option<f64>,
    last_fuel: Option<f64>,
    /// The radiator is opening right now (on its own, or by your hand).
    radiator_opening: bool,
    turn: Ema,
    erate: Ema,
    burn: Burn,
    /// Water and oil over the last [`HEAT_TREND_S`].
    temps: VecDeque<(f64, Option<f64>, Option<f64>)>,
    wep_start: Option<f64>,
    wep_total: f64,
    last_wep_tick: Option<f64>,
    piston: bool,
    pub info: FlightInfo,
}

pub struct VehicleLimits {
    /// `None`: this engine has no temperature limit.
    pub water_warn_c: Option<f64>,
    pub oil_warn_c: Option<f64>,
    pub wep_limit_s: Option<f64>,
}

impl FlightTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Feed one sample. `t` is seconds since an arbitrary epoch.
    pub fn update(
        &mut self,
        t: f64,
        st: &State,
        ind: &Indicators,
        map: Option<(&MapInfo, &[MapObj])>,
        limits: &VehicleLimits,
    ) {
        let dt = self.last_t.map(|l| (t - l).max(1e-3)).unwrap_or(0.0);
        self.piston = st.piston();
        let i = &mut self.info;
        i.tas_kmh = st.tas_kmh();
        i.ias_kmh = st.ias_kmh();
        i.alt_m = st.altitude_m();
        i.vy_ms = st.vy_ms();
        i.ny = st.ny();
        i.mach = st.mach();
        i.aoa_deg = st.aoa_deg();
        i.throttle_pct = st.throttle_pct();
        i.water_c = st.water_temp_c();
        i.oil_c = st.oil_temp_c();
        let rad = st.radiator_pct();
        self.radiator_opening = matches!((rad, i.radiator_pct), (Some(r), Some(l)) if r > l + 0.5);
        i.radiator_pct = rad;
        i.fuel_kg = st.fuel_kg();
        i.fuel_max_kg = st.fuel_max_kg();
        i.water_warn_c = limits.water_warn_c;
        i.oil_warn_c = limits.oil_warn_c;
        i.wep_limit_s = limits.wep_limit_s;

        // Energy height and its rate.
        if let (Some(h), Some(v)) = (i.alt_m, i.tas_kmh) {
            let v = v / 3.6;
            let e = h + v * v / (2.0 * G);
            i.energy_height_m = Some(e);
            if let (Some(le), true) = (self.last_energy, dt > 0.0) {
                i.energy_rate_ms = Some(self.erate.push((e - le) / dt, dt, 1.0));
            }
            self.last_energy = Some(e);
        }

        // Turn rate from compass heading, with wrap-around.
        if let Some(hd) = ind.compass_deg() {
            if let (Some(lh), true) = (self.last_heading, dt > 0.0) {
                let mut d = hd - lh;
                if d > 180.0 {
                    d -= 360.0;
                } else if d < -180.0 {
                    d += 360.0;
                }
                let inst = (d / dt).abs();
                // A heading jump (respawn, teleport, a stalled poll) is not a turn:
                // no aircraft changes heading at > MAX_TURN_DPS. Rebase instead of
                // feeding a huge spike into the average.
                if inst <= MAX_TURN_DPS && dt <= MAX_TURN_GAP_S {
                    let r = self.turn.push(inst, dt, 0.8);
                    i.turn_rate_dps = Some(r);
                    i.turn_time_s = if r > 1.0 { Some(360.0 / r) } else { None };
                }
            }
            self.last_heading = Some(hd);
        }

        // WEP timer: throttle above 100% means WEP.
        let wep = i.throttle_pct.map(|p| p > 100.5).unwrap_or(false);
        if wep {
            let start = *self.wep_start.get_or_insert(t);
            if let Some(lt) = self.last_wep_tick {
                self.wep_total += t - lt;
            }
            self.last_wep_tick = Some(t);
            i.wep_elapsed_s = t - start;
        } else {
            self.wep_start = None;
            self.last_wep_tick = None;
            i.wep_elapsed_s = 0.0;
        }
        i.wep_active = wep;
        i.wep_total_s = self.wep_total;

        while self.temps.front().is_some_and(|x| t - x.0 > HEAT_TREND_S) {
            self.temps.pop_front();
        }
        self.temps.push_back((t, i.water_c, i.oil_c));

        // Fuel burn and how long the rest lasts.
        if let (Some(f), Some(lf), true) = (i.fuel_kg, self.last_fuel, dt > 0.0) {
            let used = lf - f;
            // Faster than a whole tank a minute is no engine: a burning or broken
            // aircraft dumping its fuel (seen in a real air battle: 10 kg every
            // 0.2 s while going down).
            let cap = i.fuel_max_kg.filter(|m| *m > 0.0).map_or(f64::INFINITY, |m| m * dt / 60.0);
            if used < -2.0 {
                // Refuelled at the airfield or respawned: the old rate is
                // another aircraft's.
                self.burn = Burn::default();
            } else if used > 0.0 && used <= cap.max(FUEL_STEP_KG) {
                self.burn.add(t, used);
            }
            i.fuel_burn_kg_min = self.burn.rate(t);
            i.fuel_minutes = i.fuel_burn_kg_min.filter(|r| *r > 0.05).map(|r| f / r);
        }
        self.last_fuel = i.fuel_kg;

        // Distance to the nearest friendly airfield.
        if let Some((mi, objs)) = map {
            i.base_distance_km = nearest_friendly_airfield_km(mi, objs);
            i.time_to_base_min = match (i.base_distance_km, i.tas_kmh) {
                (Some(d), Some(v)) if v > 50.0 => Some(d / v * 60.0),
                _ => None,
            };
        }

        self.last_t = Some(t);
    }

    fn heat(&self, now: Option<f64>, limit: Option<f64>, of: impl Fn(&(f64, Option<f64>, Option<f64>)) -> Option<f64>) -> Option<Heat> {
        let (now, limit) = (now?, limit?);
        // With nothing to compare with yet, take it as climbing.
        let climbing = self.temps.len() < 2 || self.temps.front().and_then(&of).is_none_or(|before| now >= before + HEAT_RISE_C);
        match (now >= limit, climbing) {
            (true, true) => Some(Heat::Climbing),
            (true, false) => Some(Heat::Over),
            (false, true) if now >= limit - HEAT_NEAR_C => Some(Heat::Near),
            _ => None,
        }
    }

    pub fn alerts(&self, cfg: &AlertConfig) -> Vec<Alert> {
        let i = &self.info;
        let mut out = Vec::new();
        // What to do about the heat. On WEP, drop it: with automatic engine
        // control the game shuts the radiator on WEP (a real Bf 109 F-4 went
        // 96% → 28% in a second) and opens it again off WEP. Off WEP, open a
        // radiator that's mostly shut. Nothing to add otherwise.
        let fix = match i.radiator_pct {
            _ if i.wep_active => " · ease off WEP".to_string(),
            Some(r) if r < RADIATOR_OPEN_PCT && !self.radiator_opening => format!(" · open radiator ({r:.0}%)"),
            _ => String::new(),
        };
        // One line for the whole engine.
        let flying = i.ias_kmh.is_none_or(|v| v >= PARKED_KMH);
        let water = self.heat(i.water_c, i.water_warn_c, |x| x.1).map(|h| (h, "water", i.water_c));
        let oil = self.heat(i.oil_c, i.oil_warn_c, |x| x.2).map(|h| (h, "oil", i.oil_c));
        let hot: Vec<_> = [water, oil].into_iter().flatten().filter(|_| flying).collect();
        if let Some(worst) = hot.iter().map(|h| h.0).max() {
            let (level, what) = match worst {
                Heat::Climbing => (Level::Critical, "Overheating"),
                Heat::Over => (Level::Warn, "Engine hot"),
                Heat::Near => (Level::Warn, "Heating up"),
            };
            let temps: Vec<String> = hot.iter().map(|(_, name, c)| format!("{name} {:.0}°C", c.unwrap_or_default())).collect();
            out.push(Alert { level, code: "heat", text: format!("{what}: {}{fix}", temps.join(", ")) });
        }
        if let (true, Some(limit)) = (i.wep_active, i.wep_limit_s.or(self.piston.then_some(cfg.wep_warn_s))) {
            let left = limit - i.wep_elapsed_s;
            if left <= 0.0 {
                out.push(Alert { level: Level::Critical, code: "wep", text: format!("WEP {:.0}s — past limit", i.wep_elapsed_s) });
            } else if left <= 30.0 {
                out.push(Alert { level: Level::Warn, code: "wep", text: format!("WEP {:.0}s left", left) });
            }
        }
        if let (Some(fm), Some(tb)) = (i.fuel_minutes, i.time_to_base_min) {
            if fm < tb * cfg.fuel_margin {
                out.push(Alert {
                    level: if fm < tb { Level::Critical } else { Level::Warn },
                    code: "fuel",
                    text: format!("Fuel {fm:.1} min, base {tb:.1} min away — RTB"),
                });
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.level));
        out
    }
}

/// Distance in km from the player marker to the nearest friendly airfield.
pub fn nearest_friendly_airfield_km(mi: &MapInfo, objs: &[MapObj]) -> Option<f64> {
    let (w, h) = mi.size_m()?;
    let me = objs.iter().find(|o| o.icon == "Player")?;
    let (px, py) = (me.x?, me.y?);
    objs.iter()
        .filter(|o| o.is_airfield() && matches!(o.side(), Side::Friendly | Side::Squad))
        .filter_map(|o| {
            let (cx, cy) = ((o.sx? + o.ex?) / 2.0, (o.sy? + o.ey?) / 2.0);
            Some((((cx - px) * w).powi(2) + ((cy - py) * h).powi(2)).sqrt() / 1000.0)
        })
        .min_by(|a, b| a.partial_cmp(b).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn st(v: serde_json::Value) -> State {
        serde_json::from_value(v).unwrap()
    }
    fn ind(v: serde_json::Value) -> Indicators {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn wep_timer_and_turn_rate() {
        let mut f = FlightTracker::default();
        let lim = VehicleLimits { water_warn_c: Some(110.0), oil_warn_c: Some(95.0), wep_limit_s: Some(20.0) };
        for k in 0..30 {
            let t = k as f64;
            f.update(
                t,
                &st(json!({"valid":true,"H, m":1000,"TAS, km/h":360,"throttle 1, %":110,"Mfuel, kg":300.0 - t,"water temp 1, C":100})),
                &ind(json!({"valid":true,"compass": (t * 18.0) % 360.0})),
                None,
                &lim,
            );
        }
        assert!(f.info.wep_active);
        assert!((f.info.wep_elapsed_s - 29.0).abs() < 1e-6);
        assert!((f.info.turn_rate_dps.unwrap() - 18.0).abs() < 0.5);
        assert!((f.info.turn_time_s.unwrap() - 20.0).abs() < 1.0);
        assert!(f.info.fuel_burn_kg_min.unwrap() > 50.0);
        let a = f.alerts(&AlertConfig::default());
        assert!(a.iter().any(|a| a.code == "wep" && a.level == Level::Critical));
        // energy height: 1000 + 100^2 / 19.6 ≈ 1509.9
        assert!((f.info.energy_height_m.unwrap() - 1509.9).abs() < 1.0);
    }

    #[test]
    fn afterburner_has_no_default_limit() {
        let lim = VehicleLimits { water_warn_c: None, oil_warn_c: None, wep_limit_s: None };
        for (magneto, alarms) in [(json!({}), 0), (json!({"magneto 1": 3}), 1)] {
            let mut f = FlightTracker::default();
            let mut s = json!({"valid":true,"H, m":1000,"TAS, km/h":900,"throttle 1, %":110,"oil temp 1, C":121});
            s.as_object_mut().unwrap().extend(magneto.as_object().unwrap().clone());
            for k in 0..=300 {
                f.update(k as f64, &st(s.clone()), &ind(json!({"valid":true})), None, &lim);
            }
            assert_eq!(f.alerts(&AlertConfig::default()).len(), alarms);
        }
    }

    #[test]
    fn overheat_says_what_to_do() {
        let lim = VehicleLimits { water_warn_c: Some(98.0), oil_warn_c: Some(88.0), wep_limit_s: None };
        let text = |state: serde_json::Value| {
            let mut f = FlightTracker::default();
            f.update(0.0, &st(state), &ind(json!({"valid":true})), None, &lim);
            f.alerts(&AlertConfig::default()).into_iter().map(|a| a.text).collect::<Vec<_>>()
        };
        // A real Bf 109 F-4 moment: WEP shut the radiator, water 100 °C.
        let a = text(json!({"valid":true,"throttle 1, %":110,"radiator 1, %":0,"water temp 1, C":100,"oil temp 1, C":80}));
        assert_eq!(a, ["Overheating: water 100°C · ease off WEP"]);
        // Off WEP with the radiator shut (manual engine control): open it,
        // unless it is already opening (auto control right after WEP).
        let a = text(json!({"valid":true,"throttle 1, %":100,"radiator 1, %":0,"water temp 1, C":100,"oil temp 1, C":80}));
        assert_eq!(a, ["Overheating: water 100°C · open radiator (0%)"]);
        let mut f = FlightTracker::default();
        for (k, r) in [0, 30].into_iter().enumerate() {
            let s = st(json!({"valid":true,"throttle 1, %":100,"radiator 1, %":r,"water temp 1, C":100}));
            f.update(k as f64 * 0.2, &s, &ind(json!({"valid":true})), None, &lim);
        }
        assert_eq!(f.alerts(&AlertConfig::default())[0].text, "Engine hot: water 100°C");
        // Radiator open but on WEP: the WEP is what to drop.
        let a = text(json!({"valid":true,"throttle 1, %":110,"radiator 1, %":100,"water temp 1, C":100,"oil temp 1, C":85}));
        assert_eq!(a, ["Overheating: water 100°C, oil 85°C · ease off WEP"]);
        // A twin with one radiator shut: that one counts.
        let a = text(json!({"valid":true,"throttle 1, %":100,"radiator 1, %":100,"radiator 2, %":20,"water temp 2, C":95}));
        assert_eq!(a, ["Heating up: water 95°C · open radiator (20%)"]);
        // Radiator open, no WEP: nothing to add.
        let a = text(json!({"valid":true,"throttle 1, %":100,"radiator 1, %":100,"water temp 1, C":99}));
        assert_eq!(a, ["Overheating: water 99°C"]);
    }

    #[test]
    fn heat_is_red_only_while_it_climbs() {
        // The real Bf 109 F-4 sat a degree or two over its limit for three of its
        // four minutes in the air.
        let lim = VehicleLimits { water_warn_c: Some(98.0), oil_warn_c: Some(88.0), wep_limit_s: None };
        let mut f = FlightTracker::default();
        let mut at = |t: f64, water: f64, ias: f64| {
            let s = st(json!({"valid":true,"IAS, km/h":ias,"throttle 1, %":100,"radiator 1, %":100,"water temp 1, C":water,"oil temp 1, C":70}));
            f.update(t, &s, &ind(json!({"valid":true})), None, &lim);
            f.alerts(&AlertConfig::default()).first().map(|a| (a.level, a.text.clone()))
        };
        let is = |level, text: &str| Some((level, text.to_string()));
        at(0.0, 90.0, 400.0);
        assert_eq!(at(5.0, 94.0, 400.0), is(Level::Warn, "Heating up: water 94°C"));
        assert_eq!(at(10.0, 99.0, 400.0), is(Level::Critical, "Overheating: water 99°C"));
        assert_eq!(at(25.0, 99.0, 400.0), is(Level::Critical, "Overheating: water 99°C"));
        assert_eq!(at(30.0, 99.0, 400.0), is(Level::Warn, "Engine hot: water 99°C"));
        // Coming down, and a wreck on the ground.
        assert_eq!(at(36.0, 95.0, 400.0), None);
        assert_eq!(at(40.0, 110.0, 0.0), None);
    }

    #[test]
    fn fuel_time_from_whole_kilograms() {
        // A real Bf 109 F-4: the count goes down one kilogram every 14 s or so.
        let mut f = FlightTracker::default();
        let lim = VehicleLimits { water_warn_c: None, oil_warn_c: None, wep_limit_s: None };
        let mut fly = |from: usize, to: usize, kg: &dyn Fn(f64) -> f64| {
            for k in from..to {
                let t = k as f64 * 0.2;
                f.update(t, &st(json!({"valid":true,"Mfuel, kg":kg(t).floor(),"Mfuel0, kg":296})), &ind(json!({"valid":true})), None, &lim);
            }
            (f.info.fuel_burn_kg_min, f.info.fuel_minutes)
        };
        assert_eq!(fly(0, 100, &|t| 80.9 - t / 14.0), (None, None), "one drop says nothing");
        let (burn, minutes) = fly(100, 600, &|t| 80.9 - t / 14.0);
        assert!((burn.unwrap() - 60.0 / 14.0).abs() < 0.2, "{burn:?}");
        assert!((minutes.unwrap() - 72.0 / 4.29).abs() < 1.0, "{minutes:?}");
        // Throttled right back: the time left grows before the next drop comes.
        let (slower, _) = fly(600, 800, &|_| 72.0);
        assert!(slower.is_none_or(|s| s < burn.unwrap() * 0.8), "{slower:?}");
    }

    #[test]
    fn real_cockpit_compass_and_fuel_dump() {
        // A real Bf 109 F-4: heading in "compass1"; shot down, it lost 10 kg of
        // fuel every 0.2 s, then respawned with a full load.
        let mut f = FlightTracker::default();
        let lim = VehicleLimits { water_warn_c: Some(110.0), oil_warn_c: Some(95.0), wep_limit_s: None };
        let mut fuel = 80.0;
        for k in 0..100 {
            let t = k as f64 * 0.2;
            fuel -= 0.016; // ~5 kg/min
            let s = st(json!({"valid":true,"H, m":2000,"TAS, km/h":400,"Mfuel, kg":fuel,"Mfuel0, kg":296}));
            f.update(t, &s, &ind(json!({"valid":true,"compass1": (t * 12.0) % 360.0})), None, &lim);
        }
        assert!((f.info.turn_rate_dps.unwrap() - 12.0).abs() < 0.5);
        let cruise = f.info.fuel_burn_kg_min.unwrap();
        assert!((cruise - 4.8).abs() < 0.5, "{cruise}");
        for k in 100..110 {
            fuel = (fuel - 10.0_f64).max(0.0);
            let s = st(json!({"valid":true,"H, m":20,"TAS, km/h":0,"Mfuel, kg":fuel,"Mfuel0, kg":296}));
            f.update(k as f64 * 0.2, &s, &ind(json!({"valid":true})), None, &lim);
        }
        assert!((f.info.fuel_burn_kg_min.unwrap() - cruise).abs() < 0.5, "a fuel dump is not burn");
        let s = st(json!({"valid":true,"H, m":20,"TAS, km/h":0,"Mfuel, kg":88,"Mfuel0, kg":296}));
        f.update(22.2, &s, &ind(json!({"valid":true})), None, &lim);
        assert_eq!(f.info.fuel_burn_kg_min, None, "a refill starts a new rate");
    }

    #[test]
    fn heading_jump_is_not_a_turn() {
        let mut f = FlightTracker::default();
        let lim = VehicleLimits { water_warn_c: Some(110.0), oil_warn_c: Some(95.0), wep_limit_s: None };
        let s = st(json!({"valid":true,"H, m":1000,"TAS, km/h":360}));
        // 0.2 s ticks, flying straight at 90°, then the heading snaps to 270°.
        for k in 0..20 {
            let hd = if k < 10 { 90.0 } else { 270.0 };
            f.update(k as f64 * 0.2, &s, &ind(json!({"valid":true,"compass": hd})), None, &lim);
        }
        assert!(f.info.turn_rate_dps.unwrap() < 1.0, "got {:?}", f.info.turn_rate_dps);
        assert!(f.info.turn_time_s.is_none());
    }

    #[test]
    fn airfield_distance() {
        let mi = MapInfo { valid: true, map_min: Some([0.0, 0.0]), map_max: Some([65536.0, 65536.0]), ..Default::default() };
        let objs: Vec<MapObj> = serde_json::from_value(json!([
            {"type":"aircraft","icon":"Player","color":"#faC81E","x":0.5,"y":0.5},
            {"type":"airfield","color":"#174DFF","sx":0.5,"sy":0.6,"ex":0.5,"ey":0.6},
            {"type":"airfield","color":"#fa0C00","sx":0.5,"sy":0.51,"ex":0.5,"ey":0.51}
        ]))
        .unwrap();
        let d = nearest_friendly_airfield_km(&mi, &objs).unwrap();
        assert!((d - 6.5536).abs() < 0.01);
    }
}

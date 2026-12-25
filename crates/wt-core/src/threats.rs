//! What a tank has to look up for: the enemy's planes, helicopters and anti-air,
//! as the kill feed shows them. Only names and times that every player can read
//! in the feed, never where anyone is.

use std::collections::HashMap;

use serde::Serialize;

use crate::brdb::{BrDb, Domain, GameMode};
use crate::flight::{Alert, Level};
use crate::killfeed::{is_drone, tidy, Action, FeedEvent};

/// How long "enemy plane" stays up as an alert.
const CALL_S: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Plane,
    Heli,
    /// Looks around for a tank, or drops bombs, but nobody sits in it.
    Drone,
    AntiAir,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Threat {
    pub kind: Kind,
    pub player: String,
    pub vehicle: String,
    pub br: Option<f32>,
    /// Kills in this vehicle.
    pub kills: u32,
    /// Battle second of its last line in the feed.
    pub t: f64,
    /// That line was its end.
    pub down: bool,
}

#[derive(Debug, Clone, Default)]
struct Sighting {
    kills: u32,
    t: f64,
    down: bool,
    /// Which time out this is: it goes up when one that was down shows up again.
    sortie: u32,
}

/// Every vehicle in the feed, by player.
#[derive(Debug, Default)]
pub struct Sightings {
    seen: HashMap<(String, String), Sighting>,
    /// When each of them was first known to be an enemy's, and on which sortie.
    called: HashMap<(String, String), (u32, f64)>,
}

/// Anti-air, planes and helicopters. `None` for everything else.
pub fn kind_of(db: &BrDb, vehicle: &str, mode: GameMode) -> Option<(Kind, f32)> {
    let r = db.resolve(vehicle, mode, Some(Domain::Ground))?;
    let kind = match r.domain {
        _ if is_drone(vehicle) => Kind::Drone,
        Domain::Air => Kind::Plane,
        Domain::Heli => Kind::Heli,
        Domain::Ground if db.by_id(&r.id)?.class == "exp_SPAA" => Kind::AntiAir,
        _ => return None,
    };
    Some((kind, r.br))
}

impl Sightings {
    /// `actor` and `target` are the keys the player table uses.
    pub fn add(&mut self, t: f64, ev: &FeedEvent, actor: &str, target: Option<&str>) {
        let ends = matches!(ev.action, Action::Crashed | Action::Wrecked);
        let kill = ev.action.is_kill() && (ev.target.is_some() || ev.ai_target.is_some());
        let s = self.seen.entry((actor.to_string(), ev.actor.vehicle.clone())).or_default();
        s.t = t;
        if ends {
            s.down = true;
        } else if ev.action != Action::Achievement && std::mem::take(&mut s.down) {
            // A medal can still come in after the end; anything else means it is out again.
            s.sortie += 1;
        }
        if kill && ev.target.is_some() {
            s.kills += 1;
        }
        if let (Some(target), Some(v)) = (target, &ev.target) {
            let s = self.seen.entry((target.to_string(), v.vehicle.clone())).or_default();
            s.t = t;
            if ev.action.is_kill() {
                s.down = true;
            } else if std::mem::take(&mut s.down) {
                s.sortie += 1;
            }
        }
    }

    /// The enemy's, those still out first, then the latest.
    pub fn threats(&mut self, now: f64, db: &BrDb, mode: GameMode, mut is_enemy: impl FnMut(&str) -> bool) -> Vec<Threat> {
        let mut out = vec![];
        for (key, s) in &self.seen {
            let (player, vehicle) = key;
            if !is_enemy(player) {
                continue;
            }
            let Some((kind, br)) = kind_of(db, vehicle, mode) else { continue };
            if !s.down && self.called.get(key).is_none_or(|(n, _)| *n != s.sortie) {
                self.called.insert(key.clone(), (s.sortie, now));
            }
            out.push(Threat { kind, player: player.clone(), vehicle: vehicle.clone(), br: Some(br), kills: s.kills, t: s.t, down: s.down });
        }
        out.sort_by(|a, b| a.down.cmp(&b.down).then(b.t.total_cmp(&a.t)).then(a.player.cmp(&b.player)));
        out
    }

    /// They left the game.
    pub fn gone(&mut self, player: &str) {
        self.seen.retain(|(p, _), _| p != player);
    }

    /// "Enemy plane: Su-25", for a few seconds after it shows up. While you fly
    /// yourself (`airborne`: since when), anti-air counts too, and what is known to
    /// be out there is said once as you take off.
    pub fn alerts(&self, now: f64, threats: &[Threat], airborne: Option<f64>) -> Vec<Alert> {
        let new = |t: &Threat| self.called.get(&(t.player.clone(), t.vehicle.clone())).is_some_and(|(_, at)| now - at < CALL_S);
        let up = |t: &&Threat| !t.down;
        let mut out: Vec<Alert> = threats
            .iter()
            .filter(up)
            .filter(|t| matches!(t.kind, Kind::Plane | Kind::Heli) && new(t))
            .take(2)
            .map(|t| Alert {
                level: Level::Warn,
                code: if t.kind == Kind::Heli { "enemy_heli" } else { "enemy_plane" },
                text: format!("Enemy {}: {}", if t.kind == Kind::Heli { "helicopter" } else { "plane" }, tidy(&t.vehicle)),
            })
            .collect();
        if let Some(since) = airborne {
            let taking_off = now - since < CALL_S;
            let mut names: Vec<String> = vec![];
            for t in threats.iter().filter(up).filter(|t| t.kind == Kind::AntiAir && (taking_off || new(t))) {
                let name = tidy(&t.vehicle);
                if !names.contains(&name) && names.len() < 3 {
                    names.push(name);
                }
            }
            if !names.is_empty() {
                out.push(Alert { level: Level::Warn, code: "enemy_aa", text: format!("Enemy anti-air: {}", names.join(", ")) });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::killfeed::parse;

    fn feed(s: &mut Sightings, t: f64, line: &str) {
        let ev = parse(line).unwrap();
        let target = ev.target.as_ref().map(|x| x.player.clone());
        s.add(t, &ev, &ev.actor.player.clone(), target.as_deref());
    }

    #[test]
    fn follows_enemy_aircraft_through_the_feed() {
        let db = BrDb::bundled();
        let enemy = |p: &str| p == "Ivan" || p == "Oleg";
        let mut s = Sightings::default();
        feed(&mut s, 60.0, "Ivan (Su-25) destroyed Bob (M1 Abrams)");
        feed(&mut s, 61.0, "Joe (A-10A) destroyed Oleg (T-80B)");
        let v = s.threats(60.5, &db, GameMode::Realistic, enemy);
        // Your side's plane and the enemy's tank are not on the list.
        assert_eq!(v.iter().map(|t| (t.vehicle.as_str(), t.kind, t.kills, t.down)).collect::<Vec<_>>(), [("Su-25", Kind::Plane, 1, false)]);
        assert_eq!(s.alerts(61.0, &v, None)[0].text, "Enemy plane: Su-25");
        assert!(s.alerts(70.0, &v, None).is_empty());
        // Shot down, and out again later.
        feed(&mut s, 90.0, "Bob (M247) shot down Ivan (Su-25)");
        let v = s.threats(90.0, &db, GameMode::Realistic, enemy);
        assert!(v[0].down && s.alerts(90.0, &v, None).is_empty());
        feed(&mut s, 91.0, "Ivan (Su-25) has achieved \"Avenger\"");
        assert!(s.threats(91.0, &db, GameMode::Realistic, enemy)[0].down);
        feed(&mut s, 200.0, "Ivan (Su-25) set afire Bob (M247)");
        let v = s.threats(200.0, &db, GameMode::Realistic, enemy);
        assert!(!v[0].down);
        assert_eq!(s.alerts(201.0, &v, None).len(), 1);
    }

    #[test]
    fn anti_air_matters_once_you_fly() {
        let db = BrDb::bundled();
        let mut s = Sightings::default();
        feed(&mut s, 60.0, "Ivan (2S6) shot down Bob (A-10A)");
        feed(&mut s, 61.0, "Oleg (Recon Micro) set afire Bob (M247)");
        let mut at = |t: f64, airborne| {
            let v = s.threats(t, &db, GameMode::Realistic, |p| p != "Bob");
            s.alerts(t, &v, airborne).into_iter().map(|a| a.text).collect::<Vec<_>>()
        };
        assert!(at(61.0, None).is_empty(), "no word on anti-air in a tank, nor on a drone");
        assert_eq!(at(200.0, Some(199.0)), ["Enemy anti-air: 2S6"]);
        assert!(at(210.0, Some(199.0)).is_empty());
        s.gone("Ivan");
        assert_eq!(s.threats(211.0, &db, GameMode::Realistic, |p| p != "Bob").len(), 1);
    }

    #[test]
    fn knows_anti_air_and_helicopters() {
        let db = BrDb::bundled();
        let kind = |v: &str| kind_of(&db, v, GameMode::Realistic).map(|k| k.0);
        assert_eq!(kind("ZSU-23-4M4"), Some(Kind::AntiAir));
        assert_eq!(kind("Mi-24V"), Some(Kind::Heli));
        assert_eq!(kind("Recon Micro"), Some(Kind::Drone));
        assert_eq!(kind("T-80B"), None);
        assert_eq!(kind("Nothing like it"), None);
    }
}

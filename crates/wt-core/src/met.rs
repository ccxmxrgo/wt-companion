//! Players you have met before. Your own recorded kill feeds say in how many
//! earlier battles someone was there, and what the two of you did to each other.

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::Result;
use rusqlite::params;
use serde::Serialize;

use crate::config::strip_tag;
use crate::killfeed::tidy;
use crate::recorder::Recorder;

/// Two recordings that share this many players are one battle cut in two (the
/// app or the game was restarted in the middle). Strangers don't meet in such
/// numbers: in 81 real battles the most regulars in one was seven.
const SAME_BATTLE: usize = 8;

/// What you and someone else did to each other in earlier battles.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Met {
    pub battles: u32,
    pub killed_you: u32,
    pub you_killed: u32,
    /// When the last of those battles began.
    pub last: String,
    /// What they were last seen in there.
    pub vehicle: String,
}

#[derive(Debug, Clone, Default)]
struct Seen {
    battles: BTreeSet<i64>,
    killed_you: Vec<i64>,
    you_killed: Vec<i64>,
    vehicle: String,
}

/// Everyone in your recorded battles.
#[derive(Debug, Default)]
pub struct Regulars {
    players: HashMap<String, Seen>,
    /// When each battle began.
    began: HashMap<i64, String>,
    /// The newest recorded battle.
    newest: Option<i64>,
}

/// A name as the same player's next battle will spell it: without the squadron tag
/// and the game's icon characters.
pub fn plain_name(raw: &str) -> String {
    strip_tag(&tidy(raw)).to_lowercase()
}

impl Regulars {
    /// What earlier battles say about `player`, leaving out `same`, a recording of
    /// this very battle (see [`Regulars::same_battle`]).
    pub fn met(&self, player: &str, same: Option<i64>) -> Option<Met> {
        let s = self.players.get(&plain_name(player))?;
        let other = |id: &&i64| Some(**id) != same;
        let last = s.battles.iter().rfind(other)?;
        Some(Met {
            battles: s.battles.iter().filter(other).count() as u32,
            killed_you: s.killed_you.iter().filter(other).count() as u32,
            you_killed: s.you_killed.iter().filter(other).count() as u32,
            last: self.began.get(last).cloned().unwrap_or_default(),
            vehicle: s.vehicle.clone(),
        })
    }

    /// The last recorded battle, if the players here now show it is this one.
    pub fn same_battle<'a>(&self, now: impl Iterator<Item = &'a str>) -> Option<i64> {
        let newest = self.newest?;
        let shared = now.filter(|p| self.players.get(&plain_name(p)).is_some_and(|s| s.battles.contains(&newest))).count();
        (shared >= SAME_BATTLE).then_some(newest)
    }
}

impl Recorder {
    /// Read everyone out of the recorded battles before `current`.
    pub fn regulars(&self, current: Option<i64>) -> Result<Regulars> {
        let mut out = Regulars::default();
        let current = current.unwrap_or(i64::MAX);
        let mut q = self.db.prepare("SELECT id, started_at FROM matches WHERE id < ?1")?;
        for row in q.query_map([current], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, at) = row?;
            out.began.insert(id, at);
        }
        let mut q = self.db.prepare(
            "SELECT match_id, actor, actor_vehicle, target, target_vehicle, action IN ('destroyed','shot_down'), by_me, on_me
             FROM events WHERE match_id < ?1 ORDER BY match_id, t",
        )?;
        let mut rows = q.query(params![current])?;
        // Recordings are read in order; one that repeats the players of the one
        // before it is the same battle, and is counted as that one.
        let (mut battle, mut players, mut before) = (i64::MIN, HashSet::new(), (i64::MIN, HashSet::<String>::new()));
        let mut lines: Vec<(String, String, bool, bool)> = vec![];
        let mut newest = None;
        let mut close = |battle: i64, players: &mut HashSet<String>, lines: &mut Vec<(String, String, bool, bool)>| {
            let id = if players.intersection(&before.1).count() >= SAME_BATTLE { before.0 } else { battle };
            for (name, vehicle, killed_you, you_killed) in lines.drain(..) {
                let s = out.players.entry(name).or_default();
                s.battles.insert(id);
                if killed_you {
                    s.killed_you.push(id);
                }
                if you_killed {
                    s.you_killed.push(id);
                }
                s.vehicle = vehicle;
            }
            if battle != i64::MIN {
                newest = Some(id);
            }
            before = (id, std::mem::take(players));
        };
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            if id != battle {
                close(battle, &mut players, &mut lines);
                battle = id;
            }
            let (kill, by_me, on_me): (bool, bool, bool) = (r.get(5)?, r.get(6)?, r.get(7)?);
            let actor: String = r.get(1)?;
            if !by_me && !actor.starts_with("[ai]") {
                let name = plain_name(&actor);
                players.insert(name.clone());
                lines.push((name, r.get(2)?, kill && on_me, false));
            }
            // An AI target has a name but no vehicle.
            if let (Some(target), Some(vehicle), false) = (r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?, on_me) {
                let name = plain_name(&target);
                players.insert(name.clone());
                lines.push((name, vehicle, false, kill && by_me));
            }
        }
        close(battle, &mut players, &mut lines);
        out.newest = newest;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::killfeed::parse;

    fn battle(r: &Recorder, lines: &[&str]) -> i64 {
        let m = r.start_match(Some("tank"), "Carlos").unwrap();
        for (i, l) in lines.iter().enumerate() {
            let ev = parse(l).unwrap();
            let mine = |a: &str| a.ends_with("Carlos");
            let on_me = ev.target.as_ref().is_some_and(|t| mine(&t.player));
            r.add_event(m, i as f64, &ev, l, mine(&ev.actor.player), on_me).unwrap();
        }
        r.end_match(m, 300.0, None).unwrap();
        m
    }

    #[test]
    fn remembers_who_did_what_to_you() {
        let r = Recorder::in_memory().unwrap();
        battle(&r, &["=ABC= Ivan (T-80B) destroyed Carlos (M1)", "Carlos (M1) destroyed Hans (Leopard 2A4)", "[ai] Tank (T-34) destroyed Bob (M1)"]);
        // Same player, new squadron, icon in front.
        battle(&r, &["\u{22c7} ^XYZ^ Ivan (T-72A) destroyed Carlos (M1)", "Carlos (M1) destroyed Ivan (T-72A)"]);
        let now = r.start_match(Some("tank"), "Carlos").unwrap();
        r.add_event(now, 1.0, &parse("Ivan (T-90A) destroyed Bob (M1)").unwrap(), "x", false, false).unwrap();
        let g = r.regulars(Some(now)).unwrap();
        let ivan = g.met("Ivan", None).unwrap();
        assert_eq!((ivan.battles, ivan.killed_you, ivan.you_killed), (2, 2, 1));
        assert_eq!(ivan.vehicle, "T-72A");
        assert!(!ivan.last.is_empty());
        assert_eq!(g.met("Hans", None).unwrap().you_killed, 1);
        assert_eq!(g.met("Nobody", None), None);
        assert_eq!(g.met("[ai] Tank", None), None);
    }

    #[test]
    fn a_battle_recorded_in_two_parts_is_one() {
        // Real case of 2026-12-11: the app was restarted mid-battle, and all thirty
        // players looked like old acquaintances.
        let r = Recorder::in_memory().unwrap();
        let crowd: Vec<String> = (0..9).map(|i| format!("Foe{i} (T-80B) destroyed Friend{i} (M1)")).collect();
        let crowd: Vec<&str> = crowd.iter().map(String::as_str).collect();
        battle(&r, &crowd);
        battle(&r, &crowd);
        let g = r.regulars(None).unwrap();
        assert_eq!(g.met("Foe1", None).unwrap().battles, 1);
        // The battle on screen is that one too.
        let names: Vec<String> = (0..9).map(|i| format!("Foe{i}")).collect();
        let last = battle(&r, &crowd[..1]);
        let g = r.regulars(Some(last)).unwrap();
        let same = g.same_battle(names.iter().map(String::as_str));
        assert!(same.is_some());
        assert_eq!(g.met("Foe1", same), None);
        assert_eq!(g.same_battle(["Foe1", "Foe2"].into_iter()), None);
    }
}

//! What your recorded battles say about you: the notes on a battle that just
//! ended, your medals, your records and the time of day you play best.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, FixedOffset, Local, Timelike};
use serde::Serialize;

use crate::config::strip_tag;
use crate::killfeed::{is_drone, medal, short_for, tidy};
use crate::maps::MapFrame;
use crate::recorder::Recorder;

/// "Usual" needs this many battles behind it, and looks at no more than the last...
const USUAL_MIN: usize = 10;
const USUAL_OF: usize = 30;
/// A vehicle's own record needs this many battles in it before.
const VEHICLE_MIN: usize = 3;

/// One line about a finished battle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// "good", "bad" or "plain".
    pub tone: &'static str,
    pub text: String,
}

fn note(tone: &'static str, text: String) -> Note {
    Note { tone, text }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MedalStat {
    pub name: String,
    pub count: u32,
    /// The most of them in one battle.
    pub best: u32,
    /// The battle you last got it in, and when that was.
    pub match_id: i64,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    pub name: &'static str,
    pub value: f64,
    /// What `value` counts: "kills", "medals", "s".
    pub unit: &'static str,
    pub match_id: i64,
    pub at: String,
    pub vehicle: String,
}

/// Your battles in one part of the day.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayPart {
    pub name: &'static str,
    pub hours: &'static str,
    pub battles: u32,
    pub kills: u32,
    pub deaths: u32,
    pub won: u32,
    pub lost: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub medals: Vec<MedalStat>,
    pub records: Vec<Record>,
    pub day: Vec<DayPart>,
}

/// One battle as the notes and records need it.
#[derive(Debug, Clone, Default)]
struct Past {
    id: i64,
    at: String,
    duration: f64,
    army: String,
    result: Option<String>,
    map: Option<String>,
    vehicles: Vec<String>,
    /// Your kills and deaths, in battle seconds.
    kills: Vec<f64>,
    /// What you made each kill in.
    kills_in: Vec<String>,
    deaths: Vec<f64>,
    /// Who killed you, in what.
    killers: Vec<(String, String)>,
    medals: Vec<String>,
}

impl Past {
    /// Your longest run of kills without dying.
    fn streak(&self) -> usize {
        let mut best = 0;
        let mut from = f64::MIN;
        for end in self.deaths.iter().copied().chain([f64::MAX]) {
            // Killing each other in the same second still counts for this life.
            best = best.max(self.kills.iter().filter(|t| **t > from && **t <= end).count());
            from = end;
        }
        best
    }

    /// The full name of one of your vehicles from the shorter one the feed may use
    /// ("P-51D" for the P-51D-20-NA).
    fn own_name(&self, feed: &str) -> String {
        let feed = tidy(feed);
        let full = self.vehicles.iter().find(|v| **v == feed).or_else(|| self.vehicles.iter().find(|v| short_for(&feed, v)));
        full.cloned().unwrap_or(feed)
    }

    fn kills_with(&self, vehicle: &str) -> usize {
        self.kills_in.iter().filter(|v| *v == vehicle).count()
    }

    /// Your longest time without dying: the whole battle, or the longest wait for a
    /// death. What comes after the last one isn't counted; you may have been out.
    fn longest_life(&self) -> f64 {
        let mut from = 0.0;
        let lives = self.deaths.iter().map(|end| end - std::mem::replace(&mut from, *end));
        lives.reduce(f64::max).unwrap_or(self.duration)
    }

    /// The most kills within one minute.
    fn best_minute(&self) -> usize {
        self.kills.iter().map(|from| self.kills.iter().filter(|t| (*from..=from + 60.0).contains(*t)).count()).max().unwrap_or(0)
    }

    /// How long your first life lasted.
    fn first_life(&self) -> f64 {
        self.deaths.first().copied().unwrap_or(self.duration)
    }

    fn vehicle(&self) -> String {
        self.vehicles.join(", ")
    }
}

impl Recorder {
    /// Every finished battle, oldest first.
    fn past(&self) -> Result<Vec<Past>> {
        let mut out: Vec<Past> = vec![];
        let mut at: HashMap<i64, usize> = HashMap::new();
        let mut q = self.db.prepare("SELECT id, started_at, duration_s, army, result, map FROM matches WHERE ended_at IS NOT NULL ORDER BY id")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let id = r.get(0)?;
            at.insert(id, out.len());
            out.push(Past {
                id,
                at: r.get(1)?,
                duration: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                army: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                result: r.get(4)?,
                map: r.get(5)?,
                ..Default::default()
            });
        }
        let mut q = self.db.prepare("SELECT match_id, vehicle_name FROM match_vehicles WHERE vehicle_id NOT LIKE 'dummy%' ORDER BY rowid")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            if let Some(i) = at.get(&r.get(0)?) {
                out[*i].vehicles.push(tidy(&r.get::<_, String>(1)?));
            }
        }
        let mut q = self.db.prepare(
            "SELECT match_id, t, action, by_me, on_me, actor, actor_vehicle, raw, target_vehicle
             FROM events WHERE by_me = 1 OR on_me = 1 ORDER BY match_id, t",
        )?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let Some(i) = at.get(&r.get(0)?) else { continue };
            let b = &mut out[*i];
            let (t, action): (f64, String) = (r.get(1)?, r.get(2)?);
            let (by_me, on_me): (bool, bool) = (r.get(3)?, r.get(4)?);
            // The same counting as `MY_KILL` and `MY_DEATH` in the recorder.
            let (own, target): (String, Option<String>) = (r.get(6)?, r.get(8)?);
            match action.as_str() {
                "destroyed" | "shot_down" => {
                    if target.as_deref().is_some_and(is_drone) {
                        continue;
                    }
                    if on_me {
                        b.deaths.push(t);
                        if !by_me {
                            b.killers.push((strip_tag(&r.get::<_, String>(5)?).to_string(), tidy(&own)));
                        }
                    } else if by_me && target.is_some() {
                        b.kills.push(t);
                        let v = b.own_name(&own);
                        b.kills_in.push(v);
                    }
                }
                "crashed" | "wrecked" if by_me && !is_drone(&own) => b.deaths.push(t),
                "achievement" if by_me => b.medals.extend(medal(&r.get::<_, String>(7)?).map(|m| m.name)),
                _ => {}
            }
        }
        Ok(out)
    }

    /// What stands out in one battle against everything before it. At most five
    /// lines, the best news first.
    pub fn debrief(&self, id: i64) -> Result<Vec<Note>> {
        let all = self.past()?;
        let Some(i) = all.iter().position(|b| b.id == id) else { return Ok(vec![]) };
        let b = &all[i];
        let before: Vec<&Past> = all[..i].iter().filter(|p| p.army == b.army).collect();
        let mut out = vec![];
        records_broken(b, &before, &mut out);
        against_usual(b, &before, &mut out);
        repeat_killers(b, &before, &mut out);
        out.extend(self.costly_square(b, &all[..i])?);
        out.truncate(5);
        Ok(out)
    }

    /// "D4 has cost you 3 lives on Mozdok", when this battle added one.
    fn costly_square(&self, b: &Past, before: &[Past]) -> Result<Option<Note>> {
        let Some(key) = &b.map else { return Ok(None) };
        let names = self.map_names()?;
        let Some(name) = names.get(key) else { return Ok(None) };
        let frame: String = self.db.query_row("SELECT frame FROM maps WHERE key = ?1", [key], |r| r.get(0))?;
        let frame: MapFrame = serde_json::from_str(&frame)?;
        let square = |p: &Past, t: f64| -> Result<Option<String>> {
            Ok(self.position(p.id, t, p.map.as_deref())?.and_then(|[x, y]| frame.square(x, y)))
        };
        let mut n: BTreeMap<String, u32> = BTreeMap::new();
        for t in &b.deaths {
            if let Some(sq) = square(b, *t)? {
                *n.entry(sq).or_default() += 1;
            }
        }
        let mut good: BTreeMap<String, u32> = BTreeMap::new();
        let here = before.iter().filter(|p| p.map.as_ref().is_some_and(|k| names.get(k) == Some(name)));
        for p in here.clone() {
            for t in &p.deaths {
                if let Some(c) = square(p, *t)?.and_then(|sq| n.get_mut(&sq)) {
                    *c += 1;
                }
            }
        }
        let Some((worst, c)) = n.into_iter().max_by_key(|(_, c)| *c).filter(|(_, c)| *c >= 3) else { return Ok(None) };
        for p in here.chain([b]) {
            for t in &p.kills {
                if let Some(sq) = square(p, *t)?.filter(|sq| *sq != worst) {
                    *good.entry(sq).or_default() += 1;
                }
            }
        }
        // Where it goes better, when there is such a place.
        let instead = good.into_iter().max_by_key(|(_, c)| *c).filter(|(_, c)| *c >= 3);
        let instead = instead.map(|(sq, c)| format!(" In {sq} you scored {c} kills.")).unwrap_or_default();
        Ok(Some(note("bad", format!("{worst} has now cost you {c} lives on {name}.{instead}"))))
    }

    /// The medals of one battle, in the order they came.
    pub fn match_medals(&self, id: i64) -> Result<Vec<MedalStat>> {
        let past = self.past()?;
        Ok(past.iter().find(|b| b.id == id).map(|b| tally(std::slice::from_ref(b))).unwrap_or_default())
    }

    pub fn progress(&self) -> Result<Progress> {
        let all = self.past()?;
        let mut medals = tally(&all);
        medals.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
        Ok(Progress { medals, records: records(&all), day: day_parts(&all, |t| t.with_timezone(&Local).hour()) })
    }
}

fn tally(battles: &[Past]) -> Vec<MedalStat> {
    let mut out: Vec<MedalStat> = vec![];
    for b in battles {
        for name in &b.medals {
            let i = out.iter().position(|m| m.name == *name).unwrap_or_else(|| {
                out.push(MedalStat { name: name.clone(), count: 0, best: 0, match_id: 0, at: String::new() });
                out.len() - 1
            });
            let m = &mut out[i];
            m.count += 1;
            m.best = m.best.max(b.medals.iter().filter(|n| *n == name).count() as u32);
            (m.match_id, m.at) = (b.id, b.at.clone());
        }
    }
    out
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn clock(s: f64) -> String {
    format!("{}:{:02}", s as u64 / 60, s as u64 % 60)
}

fn records_broken(b: &Past, before: &[&Past], out: &mut Vec<Note>) {
    let kills = b.kills.len();
    let kind = if b.army == "air" { "in planes" } else { "in tanks" };
    let best = before.iter().map(|p| p.kills.len()).max().unwrap_or(0);
    if before.len() >= USUAL_MIN && kills >= 3 && kills > best {
        out.push(note("good", format!("{}: your best battle {kind} so far. It was {best}.", plural(kills, "kill"))));
    } else {
        // One vehicle's own best: only what was scored in it counts.
        let best = b.vehicles.iter().filter_map(|v| {
            let with: Vec<usize> = before.iter().filter(|p| p.vehicles.contains(v)).map(|p| p.kills_with(v)).collect();
            let (now, top) = (b.kills_with(v), with.iter().copied().max()?);
            (with.len() >= VEHICLE_MIN && now >= 3 && now > top).then_some((v, now, top))
        });
        if let Some((v, now, top)) = best.max_by_key(|(_, now, _)| *now) {
            out.push(note("good", format!("{} in the {v}: your best battle with it. It was {top}.", plural(now, "kill"))));
        }
    }
    let streak = b.streak();
    if streak >= 3 {
        let longest = before.iter().map(|p| p.streak()).max().unwrap_or(0);
        let more = if before.len() >= USUAL_MIN && streak > longest { ": your longest run" } else { "" };
        // Said once: a battle without a death is all one run.
        if !(b.deaths.is_empty() && out.iter().any(|n| n.tone == "good") && more.is_empty()) {
            out.push(note("good", format!("{streak} kills in a row without dying{more}.")));
        }
    }
}

fn against_usual(b: &Past, before: &[&Past], out: &mut Vec<Note>) {
    let recent = &before[before.len().saturating_sub(USUAL_OF)..];
    if recent.len() < USUAL_MIN {
        return;
    }
    let mean = |f: &dyn Fn(&Past) -> usize| recent.iter().map(|p| f(p)).sum::<usize>() as f64 / recent.len() as f64;
    let (k, d) = (mean(&|p| p.kills.len()), mean(&|p| p.deaths.len()));
    let (kills, deaths) = (b.kills.len(), b.deaths.len());
    // How the battle went is one figure, the margin: 1 for 0 can be as good as 4 for 3.
    let margin = (kills as f64 - deaths as f64) - (k - d);
    let (tone, word) = if margin >= 1.0 { ("good", "Better than usual") } else if margin <= -1.0 { ("bad", "Worse than usual") } else { ("plain", "About as usual") };
    out.push(note(tone, format!("{word}: your last {} battles average {k:.1} kills and {d:.1} deaths.", recent.len())));
    let mut lives: Vec<f64> = recent.iter().filter(|p| !p.deaths.is_empty()).map(|p| p.first_life()).collect();
    if lives.len() < USUAL_MIN || b.deaths.is_empty() {
        return;
    }
    lives.sort_by(f64::total_cmp);
    let (usual, life) = (lives[lives.len() / 2], b.first_life());
    if life < usual * 0.5 {
        out.push(note("bad", format!("Your first life lasted {}. It usually lasts {}.", clock(life), clock(usual))));
    } else if life > usual * 2.0 {
        out.push(note("good", format!("Your first life lasted {}. It usually lasts {}.", clock(life), clock(usual))));
    }
}

fn repeat_killers(b: &Past, before: &[&Past], out: &mut Vec<Note>) {
    let mut done = HashSet::new();
    // Newest first: "last in" is the vehicle of the last time.
    for (player, vehicle) in b.killers.iter().rev() {
        let n = b.killers.iter().filter(|(p, _)| p == player).count();
        if n >= 2 && done.insert(player.clone()) {
            let times = if n == 2 { "twice".to_string() } else { format!("{n} times") };
            out.push(note("bad", format!("{} got you {times}, last in the {vehicle}.", player)));
        }
    }
    // The vehicle that kills you most, when it did it again.
    let mut n: HashMap<&str, usize> = HashMap::new();
    for (_, v) in before.iter().flat_map(|p| &p.killers).chain(&b.killers) {
        *n.entry(v).or_default() += 1;
    }
    let Some(most) = n.values().copied().max().filter(|c| *c >= 5) else { return };
    if let Some((_, v)) = b.killers.iter().find(|(_, v)| n[v.as_str()] == most) {
        let alone = n.values().filter(|c| **c == most).count() == 1;
        let rank = if alone { "more than anything else" } else { "and nothing else more often" };
        out.push(note("bad", format!("The {v} has now killed you {most} times, {rank}.")));
    }
}

fn records(all: &[Past]) -> Vec<Record> {
    let mut out = vec![];
    // Of equals the first one keeps the record.
    let mut best = |name, unit, f: &dyn Fn(&Past) -> f64| {
        let top = all.iter().map(|b| (f(b), b)).reduce(|a, b| if b.0 > a.0 { b } else { a });
        if let Some((value, b)) = top.filter(|(v, _)| *v > 0.0) {
            out.push(Record { name, value, unit, match_id: b.id, at: b.at.clone(), vehicle: b.vehicle() });
        }
    };
    best("Most kills in a battle", "kills", &|b| b.kills.len() as f64);
    best("Longest run without dying", "kills", &|b| b.streak() as f64);
    best("Most kills in one minute", "kills", &|b| b.best_minute() as f64);
    best("Longest time without dying", "s", &|b| b.longest_life());
    best("Most medals in a battle", "medals", &|b| b.medals.len() as f64);
    best("Longest battle", "s", &|b| b.duration);
    out
}

fn day_parts(all: &[Past], hour: impl Fn(DateTime<FixedOffset>) -> u32) -> Vec<DayPart> {
    let mut out: Vec<DayPart> = [("Morning", "6 to 12"), ("Afternoon", "12 to 18"), ("Evening", "18 to 24"), ("Night", "0 to 6")]
        .into_iter()
        .map(|(name, hours)| DayPart { name, hours, battles: 0, kills: 0, deaths: 0, won: 0, lost: 0 })
        .collect();
    for b in all {
        let Ok(at) = DateTime::parse_from_rfc3339(&b.at) else { continue };
        // Six hours each, the night last.
        let p = &mut out[((hour(at) + 18) % 24 / 6) as usize];
        p.battles += 1;
        p.kills += b.kills.len() as u32;
        p.deaths += b.deaths.len() as u32;
        match b.result.as_deref() {
            Some("won") => p.won += 1,
            Some("lost") => p.lost += 1,
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::killfeed::parse;
    use crate::recorder::Sample;

    /// A battle in a tank: (second, line) pairs, with "Me" as you.
    fn battle(r: &Recorder, vehicle: &str, lines: &[(f64, &str)]) -> i64 {
        let m = r.start_match(Some("tank"), "Me").unwrap();
        r.add_vehicle(m, vehicle, vehicle, Some(10.0)).unwrap();
        for (t, l) in lines {
            let ev = parse(l).unwrap();
            let on_me = ev.target.as_ref().is_some_and(|x| x.player == "Me");
            r.add_event(m, *t, &ev, l, ev.actor.player == "Me", on_me).unwrap();
        }
        r.end_match(m, 600.0, None).unwrap();
        m
    }
    fn texts(r: &Recorder, id: i64) -> Vec<String> {
        r.debrief(id).unwrap().into_iter().map(|n| format!("{}: {}", n.tone, n.text)).collect()
    }
    const KILL: &str = "Me (M1) destroyed Foe (T-80B)";
    const DEATH: &str = "Foe (T-80B) destroyed Me (M1)";

    #[test]
    fn a_first_battle_has_nothing_to_compare_with() {
        let r = Recorder::in_memory().unwrap();
        let id = battle(&r, "M1", &[(60.0, KILL), (90.0, DEATH)]);
        assert_eq!(texts(&r, id), Vec::<String>::new());
        assert!(r.debrief(999).unwrap().is_empty());
    }

    #[test]
    fn says_what_was_better_than_usual() {
        let r = Recorder::in_memory().unwrap();
        for _ in 0..10 {
            battle(&r, "M1", &[(60.0, KILL), (200.0, DEATH)]);
        }
        let id = battle(&r, "M1", &[(10.0, KILL), (20.0, KILL), (30.0, KILL), (40.0, KILL), (500.0, "Other (T-72A) destroyed Me (M1)")]);
        assert_eq!(texts(&r, id), [
            "good: 4 kills: your best battle in tanks so far. It was 1.",
            "good: 4 kills in a row without dying: your longest run.",
            "good: Better than usual: your last 10 battles average 1.0 kills and 1.0 deaths.",
            "good: Your first life lasted 8:20. It usually lasts 3:20.",
        ]);
    }

    #[test]
    fn a_vehicles_best_counts_only_its_own_kills() {
        let r = Recorder::in_memory().unwrap();
        for _ in 0..3 {
            battle(&r, "Puma u14", &[(60.0, KILL)]);
        }
        // Three kills, but in the other tank of the lineup.
        let id = battle(&r, "Puma u14", &[(10.0, KILL), (20.0, KILL), (30.0, KILL), (40.0, DEATH)]);
        assert_eq!(texts(&r, id), ["good: 3 kills in a row without dying."]);
        let puma = "Me (\u{25c4}Puma) destroyed Foe (T-80B)";
        let id = battle(&r, "Puma u14", &[(10.0, puma), (20.0, puma), (30.0, DEATH), (40.0, puma)]);
        assert_eq!(texts(&r, id), ["good: 3 kills in the Puma u14: your best battle with it. It was 0."]);
    }

    #[test]
    fn says_what_went_wrong_and_who_did_it() {
        let r = Recorder::in_memory().unwrap();
        for _ in 0..10 {
            battle(&r, "M1", &[(60.0, KILL), (200.0, DEATH)]);
        }
        let id = battle(&r, "M1", &[(50.0, DEATH), (300.0, DEATH)]);
        assert_eq!(texts(&r, id), [
            "bad: Worse than usual: your last 10 battles average 1.0 kills and 1.0 deaths.",
            "bad: Your first life lasted 0:50. It usually lasts 3:20.",
            "bad: Foe got you twice, last in the T-80B.",
            "bad: The T-80B has now killed you 12 times, more than anything else.",
        ]);
    }

    #[test]
    fn two_vehicles_can_share_the_first_place() {
        let r = Recorder::in_memory().unwrap();
        let other = "Foe (2S6) destroyed Me (M1)";
        for _ in 0..4 {
            battle(&r, "M1", &[(60.0, DEATH), (90.0, other)]);
        }
        let id = battle(&r, "M1", &[(60.0, DEATH), (90.0, other)]);
        assert!(texts(&r, id).contains(&"bad: The T-80B has now killed you 5 times, and nothing else more often.".to_string()));
    }

    #[test]
    fn scout_drones_are_neither_kills_nor_deaths() {
        let r = Recorder::in_memory().unwrap();
        let drone = "Me (M1) shot down Foe (Orion)";
        let mine = "Foe (T-80B) shot down Me (Recon Micro)";
        let id = battle(&r, "M1", &[(10.0, KILL), (20.0, drone), (30.0, mine), (40.0, DEATH)]);
        let p = r.progress().unwrap();
        assert_eq!((p.day.iter().map(|d| d.kills).sum::<u32>(), p.day.iter().map(|d| d.deaths).sum::<u32>()), (1, 1));
        let row = r.match_row(id).unwrap().unwrap();
        assert_eq!((row.kills, row.deaths), (1, 1));
        let s = r.stats().unwrap();
        assert_eq!((s.kills, s.deaths), (1, 1));
    }

    #[test]
    fn a_square_that_keeps_killing_you_is_named() {
        let r = Recorder::in_memory().unwrap();
        let frame = MapFrame { map_min: [0.0; 2], map_max: [1000.0; 2], grid_zero: Some([0.0, 1000.0]), grid_steps: Some([100.0; 2]), grid_size: Some([1000.0; 2]) };
        r.save_map("0123456789abcdef", &frame, Some("Mozdok")).unwrap();
        let mut id = 0;
        for x in [0.35, 0.31, 0.95, 0.39] {
            let m = r.start_match(Some("tank"), "Me").unwrap();
            r.add_sample(m, &Sample { t: 99.0, x: Some(x), y: Some(0.35), map: Some("0123456789abcdef".into()), ..Default::default() }).unwrap();
            r.add_event(m, 100.0, &parse(DEATH).unwrap(), DEATH, false, true).unwrap();
            r.end_match(m, 200.0, None).unwrap();
            id = m;
        }
        assert_eq!(texts(&r, id), ["bad: D4 has now cost you 3 lives on Mozdok."]);
        assert_eq!(texts(&r, id - 1), Vec::<String>::new());
        // With a place where it goes better, that place is named too.
        let m = r.start_match(Some("tank"), "Me").unwrap();
        for (t, x, line) in [(50.0, 0.15, KILL), (52.0, 0.15, KILL), (54.0, 0.15, KILL), (100.0, 0.35, DEATH)] {
            r.add_sample(m, &Sample { t: t - 1.0, x: Some(x), y: Some(0.35), map: Some("0123456789abcdef".into()), ..Default::default() }).unwrap();
            r.add_event(m, t, &parse(line).unwrap(), line, line == KILL, line == DEATH).unwrap();
        }
        r.end_match(m, 200.0, None).unwrap();
        assert!(texts(&r, m).contains(&"bad: D4 has now cost you 4 lives on Mozdok. In D2 you scored 3 kills.".to_string()));
    }

    #[test]
    fn keeps_records_and_medals() {
        let r = Recorder::in_memory().unwrap();
        let a = battle(&r, "M1", &[(10.0, KILL), (14.0, KILL), (20.0, DEATH), (30.0, KILL), (31.0, "Me (M1) has achieved \"Tank Rescuer: x1\"")]);
        let b = battle(&r, "XM1", &[(100.0, KILL), (200.0, "Me (XM1) has achieved \"Tank Rescuer: x3\""), (300.0, "Me (XM1) has achieved \"Avenger\"")]);
        let p = r.progress().unwrap();
        let rec = |n: &str| p.records.iter().find(|x| x.name == n).map(|x| (x.value, x.match_id)).unwrap();
        assert_eq!(rec("Most kills in a battle"), (3.0, a));
        assert_eq!(rec("Longest run without dying"), (2.0, a));
        assert_eq!(rec("Most kills in one minute"), (3.0, a));
        assert_eq!(rec("Longest time without dying"), (600.0, b));
        assert_eq!(rec("Most medals in a battle"), (2.0, b));
        assert_eq!(p.medals.iter().map(|m| (m.name.as_str(), m.count, m.best, m.match_id)).collect::<Vec<_>>(), [("Tank Rescuer", 2, 1, b), ("Avenger", 1, 1, b)]);
        assert_eq!(r.match_medals(a).unwrap().len(), 1);
        assert_eq!(p.day.iter().map(|d| d.battles).sum::<u32>(), 2);
    }

    #[test]
    fn sorts_battles_by_part_of_the_day() {
        let at = |h: u32| Past { at: format!("2026-12-25T{h:02}:30:00+00:00"), kills: vec![1.0], result: Some("won".into()), ..Default::default() };
        let parts = day_parts(&[at(0), at(5), at(6), at(12), at(23)], |t| t.hour());
        assert_eq!(parts.iter().map(|p| (p.name, p.battles, p.won)).collect::<Vec<_>>(), [("Morning", 1, 1), ("Afternoon", 1, 1), ("Evening", 1, 1), ("Night", 2, 2)]);
    }
}

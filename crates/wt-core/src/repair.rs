//! Puts right what older versions recorded wrongly. Runs when the database is
//! opened. Nothing is thrown away: rows that don't belong go to tables of their own
//! (`aside_…`), which nothing in the app reads, and the first time the whole database
//! is copied to `recorder-before-repair.sqlite` beside it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use rusqlite::params;

use crate::maps::MapFrame;
use crate::recorder::{add_column, Recorder, MAIN_MAP};

/// Kill-feed lines from this early all came in the first read: the feed as the game
/// had it when the recording began.
const FIRST_READ_S: f64 = 3.0;
/// Wider than any map you drive on (4 km); the maps planes fly over start at 16 km.
const AIR_MAP_M: f64 = 10_000.0;
/// Set once the maps of old samples have been checked.
const MAPS_CHECKED: i64 = 1;

/// Another player had a part in it.
const SOMEONE_ELSE: &str = "((by_me = 0 AND actor NOT LIKE '[ai]%') OR (on_me = 0 AND target_vehicle IS NOT NULL))";

impl Recorder {
    pub(crate) fn repair(&self) -> Result<()> {
        let version: i64 = self.db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < MAPS_CHECKED {
            if let Err(e) = self.back_up() {
                tracing::warn!("old battles stay as they are: no copy could be made first: {e:#}");
                return Ok(());
            }
        }
        let tx = self.db.unchecked_transaction()?;
        for t in ["matches", "match_vehicles", "samples", "events"] {
            tx.execute_batch(&format!("CREATE TABLE IF NOT EXISTS aside_{t} AS SELECT * FROM {t} WHERE 0"))?;
            let columns: Vec<String> = tx.prepare("SELECT name FROM pragma_table_info(?1)")?.query_map([t], |r| r.get(0))?.collect::<Result<_, _>>()?;
            for c in columns {
                add_column(&tx, &format!("aside_{t}"), &c)?;
            }
        }
        self.move_practice()?;
        self.move_leftovers()?;
        if version < MAPS_CHECKED {
            self.check_maps()?;
            tx.execute_batch(&format!("PRAGMA user_version = {MAPS_CHECKED}"))?;
        }
        tx.commit()?;
        Ok(())
    }

    fn back_up(&self) -> Result<()> {
        let battles: i64 = self.db.query_row("SELECT count(*) FROM matches", [], |r| r.get(0))?;
        let Some(path) = self.db.path().filter(|p| !p.is_empty() && battles > 0) else { return Ok(()) };
        let copy = Path::new(path).with_file_name("recorder-before-repair.sqlite");
        if !copy.exists() {
            // Under its own name only once it is whole.
            let part = copy.with_extension("part");
            let _ = std::fs::remove_file(&part);
            self.db.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
            std::fs::rename(&part, &copy)?;
        }
        Ok(())
    }

    fn set_aside(&self, table: &str, rows: &str, id: i64) -> Result<()> {
        let columns: Vec<String> = self.db.prepare("SELECT name FROM pragma_table_info(?1)")?.query_map([table], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let columns = columns.join(", ");
        self.db.execute(&format!("INSERT INTO aside_{table} ({columns}) SELECT {columns} FROM {table} WHERE {rows}"), [id])?;
        self.db.execute(&format!("DELETE FROM {table} WHERE {rows}"), [id])?;
        Ok(())
    }

    /// Test flights that passed for a battle: you destroyed AI targets and nobody
    /// else was ever in the feed.
    fn move_practice(&self) -> Result<()> {
        let mut q = self.db.prepare(&format!(
            "SELECT id FROM matches WHERE ended_at IS NOT NULL
               AND EXISTS (SELECT 1 FROM events WHERE match_id = matches.id AND by_me = 1 AND target IS NOT NULL AND target_vehicle IS NULL)
               AND NOT EXISTS (SELECT 1 FROM events WHERE match_id = matches.id AND {SOMEONE_ELSE})",
        ))?;
        let ids = q.query_map([], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
        for id in ids {
            for t in ["match_vehicles", "samples", "events"] {
                self.set_aside(t, "match_id = ?1", id)?;
            }
            self.set_aside("matches", "id = ?1", id)?;
            tracing::info!("battle {id} was a test flight: set aside");
        }
        Ok(())
    }

    /// The game's kill feed still holds the battle before when a new one begins.
    /// Older versions could record those lines with the new battle, and a recording
    /// that was cut in two has them in both parts. Each kill counts once, in the
    /// battle it was made in.
    fn move_leftovers(&self) -> Result<()> {
        let mut q = self.db.prepare("SELECT match_id, count(*) FROM events WHERE t < ?1 GROUP BY 1 HAVING count(*) >= 5")?;
        let first_reads = q.query_map([FIRST_READ_S], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(i64, i64)>, _>>()?;
        for (id, lines) in first_reads {
            let repeated: i64 = self.db.query_row(
                "SELECT count(*) FROM events WHERE match_id = ?1 AND t < ?2
                   AND raw IN (SELECT raw FROM events WHERE match_id = (SELECT max(id) FROM matches WHERE id < ?1))",
                params![id, FIRST_READ_S],
                |r| r.get(0),
            )?;
            let players = |when: &str| -> Result<HashSet<String>> {
                let mut q = self.db.prepare(&format!(
                    "SELECT actor FROM events WHERE match_id = ?1 AND t {when} ?2 AND by_me = 0 AND actor NOT LIKE '[ai]%'
                     UNION SELECT target FROM events WHERE match_id = ?1 AND t {when} ?2 AND on_me = 0 AND target_vehicle IS NOT NULL",
                ))?;
                let names = q.query_map(params![id, FIRST_READ_S], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
                Ok(names)
            };
            let (early, later) = (players("<")?, players(">=")?);
            // Hardly anyone from the first read is seen again: another battle's lines.
            let strangers = later.len() >= 10 && early.intersection(&later).count() * 5 < early.len();
            if !(strangers || repeated * 2 > lines) {
                continue;
            }
            self.set_aside("events", &format!("match_id = ?1 AND t < {FIRST_READ_S:.1}"), id)?;
            if strangers {
                // The verdict was worked out from the wrong battle's vehicles.
                self.db.execute("UPDATE matches SET tier_label = NULL, top_seen = NULL WHERE id = ?1", [id])?;
            }
            tracing::info!("battle {id}: {lines} kill feed lines were from an earlier one: set aside");
        }
        Ok(())
    }

    /// The game can change its map without saying so, and samples were kept under the
    /// map before. Your speed tells: over the wrong map it comes out many times too
    /// high or too low.
    fn check_maps(&self) -> Result<()> {
        let mut widths: HashMap<String, f64> = HashMap::new();
        for r in self.db.prepare("SELECT key, frame FROM maps")?.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (key, frame) = r?;
            if let Ok(f) = serde_json::from_str::<MapFrame>(&frame) {
                widths.insert(key, f.map_max[0] - f.map_min[0]);
            }
        }
        let ids = self.db.prepare("SELECT id FROM matches WHERE army = 'tank'")?.query_map([], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
        for id in ids {
            let mut runs: Vec<Run> = vec![];
            let mut q = self.db.prepare("SELECT rowid, t, x, y, alt IS NOT NULL, tas, map FROM samples WHERE match_id = ?1 AND map IS NOT NULL ORDER BY t")?;
            let mut rows = q.query([id])?;
            while let Some(r) = rows.next()? {
                let p = Point { row: r.get(0)?, t: r.get(1)?, at: r.get::<_, Option<f64>>(2)?.zip(r.get(3)?), tas: r.get::<_, Option<f64>>(5)?.unwrap_or(0.0) };
                let (flying, map): (bool, String) = (r.get(4)?, r.get(6)?);
                match runs.last_mut() {
                    Some(run) if run.flying == flying && run.map == map && p.t - run.points[run.points.len() - 1].t < 5.0 => run.points.push(p),
                    _ => runs.push(Run { flying, map, points: vec![p] }),
                }
            }
            drop(rows);
            let used: HashSet<String> = runs.iter().map(|r| r.map.clone()).collect();
            let mut moved = 0;
            for run in &runs {
                let Some(&w) = widths.get(&run.map) else { continue };
                let right = match run.width_over(w) {
                    Some(real) if (0.3..3.0).contains(&(real / w)) => continue,
                    // The battle's other map, when it is the size this one has to be.
                    Some(real) => used.iter().find(|k| widths.get(*k).is_some_and(|w| (0.6..1.6).contains(&(real / w)))).cloned(),
                    // Too short to tell, but nobody drives on a map for planes.
                    None if !run.flying && w > AIR_MAP_M => None,
                    None => continue,
                };
                for p in &run.points {
                    self.db.execute("UPDATE samples SET map = ?2 WHERE rowid = ?1", params![p.row, right])?;
                }
                moved += run.points.len();
            }
            if moved > 0 {
                self.db.execute(&format!("UPDATE matches SET map = ({MAIN_MAP}) WHERE id = ?1"), [id])?;
                tracing::info!("battle {id}: {moved} positions were under the wrong map");
            }
        }
        Ok(())
    }
}

struct Point {
    row: i64,
    t: f64,
    at: Option<(f64, f64)>,
    tas: f64,
}

/// Samples in a row, all driving or all flying, kept under one map.
struct Run {
    flying: bool,
    map: String,
    points: Vec<Point>,
}

impl Run {
    /// How wide the map really is, from how fast you crossed it. `None` when you
    /// hardly moved.
    fn width_over(&self, width: f64) -> Option<f64> {
        let moving = if self.flying { 100.0 } else { 15.0 };
        let (mut steps, mut drawn, mut driven) = (0, 0.0, 0.0);
        for w in self.points.windows(2) {
            let (Some(a), Some(b)) = (w[0].at, w[1].at) else { continue };
            let dt = w[1].t - w[0].t;
            if w[1].tas < moving || !(0.05..1.5).contains(&dt) {
                continue;
            }
            steps += 1;
            drawn += (b.0 - a.0).hypot(b.1 - a.1) * width;
            driven += w[1].tas / 3.6 * dt;
        }
        (steps >= 10 && drawn > 0.0).then_some(width * driven / drawn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::Sample;

    fn battle(r: &Recorder, vehicle: Option<&str>, dur: f64, lines: &[(f64, String)]) -> i64 {
        let m = r.start_match(Some("tank"), "Me").unwrap();
        if let Some(v) = vehicle {
            r.add_vehicle(m, v, v, Some(9.0)).unwrap();
        }
        for (t, l) in lines {
            let ev = crate::killfeed::parse(l).unwrap();
            r.add_event(m, *t, &ev, l, ev.actor.player == "Me", ev.target.as_ref().is_some_and(|x| x.player == "Me")).unwrap();
        }
        r.end_match(m, dur, Some("Full uptier: +1.0 (match top 10.0)")).unwrap();
        m
    }
    fn aside(r: &Recorder, table: &str) -> i64 {
        r.db.query_row(&format!("SELECT count(*) FROM aside_{table}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn lines_of_the_battle_before_are_not_counted_twice() {
        let r = Recorder::in_memory().unwrap();
        let foes = |team: &str, t0: f64, step: f64| (0..12).map(|i| (t0 + step * i as f64, format!("Me (M1) destroyed {team}{i} (T-80B)"))).collect::<Vec<_>>();
        let first = battle(&r, Some("M1"), 600.0, &foes("Red", 60.0, 9.0));
        // The next recording begins with the same lines, then has its own.
        let mut lines = foes("Red", 0.5, 0.0);
        lines.extend(foes("Blue", 90.0, 9.0));
        let second = battle(&r, Some("M18"), 600.0, &lines);
        // Joined late: the first read has the people you go on to meet.
        let mut lines = foes("Green", 0.5, 0.0);
        lines.extend((0..12).map(|i| (100.0 + i as f64, format!("Green{i} (T-80B) destroyed Me (M1)"))));
        let joined = battle(&r, Some("M1"), 600.0, &lines);
        r.repair().unwrap();
        r.repair().unwrap();
        let rows = r.matches(10).unwrap();
        assert_eq!(rows.iter().map(|m| (m.id, m.kills)).collect::<Vec<_>>(), [(joined, 12), (second, 12), (first, 12)]);
        assert_eq!(rows.iter().map(|m| m.tier_label.is_some()).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(aside(&r, "events"), 12);
    }

    #[test]
    fn a_test_flight_is_no_battle() {
        let r = Recorder::in_memory().unwrap();
        let line = |l: &str| vec![(50.0, l.to_string())];
        let real = battle(&r, Some("M1"), 600.0, &line("Me (M1) destroyed Foe (T-80B)"));
        let test = battle(&r, Some("uh_1b"), 190.0, &line("Me (UH-1B) destroyed M3 Bradley"));
        // Only your own crash: that can be a real battle left early.
        let crash = battle(&r, Some("p-51d"), 90.0, &line("Me (P-51D) has crashed."));
        r.repair().unwrap();
        assert_eq!(r.matches(10).unwrap().iter().map(|m| m.id).collect::<Vec<_>>(), [crash, real]);
        assert!(r.match_row(test).unwrap().is_none());
        assert_eq!((aside(&r, "matches"), aside(&r, "match_vehicles"), aside(&r, "events")), (1, 1, 1));
    }

    #[test]
    fn the_first_repair_keeps_a_copy_of_everything() {
        let dir = std::env::temp_dir().join(format!("wtc-repair-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (file, copy) = (dir.join("recorder.sqlite"), dir.join("recorder-before-repair.sqlite"));
        // Nothing to keep in a new one.
        let r = Recorder::open(&file).unwrap();
        assert!(!copy.exists());
        let test = battle(&r, Some("uh_1b"), 190.0, &[(50.0, "Me (UH-1B) destroyed M3 Bradley".to_string())]);
        r.db.execute_batch("PRAGMA user_version = 0").unwrap();
        drop(r);
        assert!(Recorder::open(&file).unwrap().match_row(test).unwrap().is_none());
        let kept = |p: &std::path::Path| rusqlite::Connection::open(p).unwrap().query_row("SELECT count(*) FROM matches", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((kept(&copy), kept(&file)), (1, 0));
        // Made once: later repairs don't replace it.
        drop(Recorder::open(&file).unwrap());
        assert_eq!(kept(&copy), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_track_goes_back_to_the_map_it_was_driven_on() {
        let r = Recorder::in_memory().unwrap();
        let frame = |w: f64| MapFrame { map_min: [0.0; 2], map_max: [w; 2], grid_zero: None, grid_steps: None, grid_size: None };
        let (ground, air) = ("00000000000000a1", "00000000000000a2");
        r.save_map(ground, &frame(4096.0), None).unwrap();
        r.save_map(air, &frame(65536.0), None).unwrap();
        // 36 km/h in a tank, 720 in a plane; `width` is the map it really was.
        let drive = |m: i64, from: f64, flying: bool, width: f64, map: &str| {
            for i in 0..40 {
                let (t, v) = (from + i as f64 * 0.6, if flying { 720.0 } else { 36.0 });
                let x = 0.1 + (t - from) * v / 3.6 / width;
                r.add_sample(m, &Sample { t, x: Some(x), y: Some(0.5), alt: flying.then_some(900.0), tas: Some(v), map: Some(map.into()), ..Default::default() }).unwrap();
            }
        };
        let m = r.start_match(Some("tank"), "Me").unwrap();
        drive(m, 0.0, false, 4096.0, ground);
        drive(m, 30.0, true, 65536.0, ground);
        drive(m, 60.0, true, 65536.0, air);
        drive(m, 90.0, false, 4096.0, air);
        r.end_match(m, 120.0, None).unwrap();
        let lost = r.start_match(Some("tank"), "Me").unwrap();
        drive(lost, 0.0, false, 4096.0, air);
        r.end_match(lost, 120.0, None).unwrap();
        r.repair().unwrap();
        let maps = |id: i64| r.samples(id).unwrap().chunks(40).map(|c| c[20].map.clone()).collect::<Vec<_>>();
        assert_eq!(maps(m), [Some(ground.into()), Some(air.into()), Some(air.into()), Some(ground.into())]);
        // The right map was never seen in that battle: better none than a wrong one.
        assert_eq!(maps(lost), [None]);
        assert_eq!(r.matches(10).unwrap().iter().map(|x| x.map.clone()).collect::<Vec<_>>(), [None, Some(ground.to_string())]);
    }
}

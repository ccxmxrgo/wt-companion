//! SQLite flight recorder + personal stats + test-flight performance table.

use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::killfeed::FeedEvent;
use crate::maps::{heat_cells, Heat, MapFrame, MapSummary};

pub struct Recorder {
    db: Connection,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchRow {
    pub id: i64,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_s: Option<f64>,
    pub army: Option<String>,
    pub vehicles: String,
    pub kills: i64,
    pub deaths: i64,
    pub tier_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    pub t: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub alt: Option<f64>,
    pub tas: Option<f64>,
    pub vy: Option<f64>,
    pub ny: Option<f64>,
    pub fuel: Option<f64>,
    pub throttle: Option<f64>,
    pub water: Option<f64>,
    pub oil: Option<f64>,
    pub energy: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EventRow {
    pub t: f64,
    pub action: String,
    pub actor: String,
    pub actor_vehicle: String,
    pub target: Option<String>,
    pub target_vehicle: Option<String>,
    pub raw: String,
    pub by_me: bool,
    pub on_me: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VehicleStat {
    pub vehicle: String,
    pub matches: i64,
    pub kills: i64,
    pub deaths: i64,
    pub kd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Killer {
    pub name: String,
    pub count: i64,
    pub vehicle: Option<String>,
}

/// Your battles at one BR, in tanks or in planes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BrStat {
    /// "tank", "air" or "ship".
    pub army: String,
    pub br: f64,
    /// Battles with a verdict.
    pub battles: i64,
    /// Something above your BR was seen; `full` of them at +1.0.
    pub uptiered: i64,
    pub full: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub matches: i64,
    pub total_minutes: f64,
    pub kills: i64,
    pub deaths: i64,
    pub per_vehicle: Vec<VehicleStat>,
    pub top_killers: Vec<Killer>,
    pub top_killer_vehicles: Vec<Killer>,
    pub victims_vehicles: Vec<Killer>,
    pub by_br: Vec<BrStat>,
}

impl Recorder {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let db = Connection::open(path)?;
        Self::init(db)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS matches (
                id INTEGER PRIMARY KEY,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                duration_s REAL,
                army TEXT,
                player TEXT,
                tier_label TEXT
            );
            CREATE TABLE IF NOT EXISTS match_vehicles (
                match_id INTEGER NOT NULL,
                vehicle_id TEXT NOT NULL,
                vehicle_name TEXT NOT NULL,
                br REAL,
                PRIMARY KEY (match_id, vehicle_id)
            );
            CREATE TABLE IF NOT EXISTS samples (
                match_id INTEGER NOT NULL,
                t REAL NOT NULL,
                x REAL, y REAL, alt REAL, tas REAL, vy REAL, ny REAL,
                fuel REAL, throttle REAL, water REAL, oil REAL, energy REAL
            );
            CREATE INDEX IF NOT EXISTS samples_match ON samples(match_id, t);
            CREATE TABLE IF NOT EXISTS events (
                match_id INTEGER NOT NULL,
                t REAL NOT NULL,
                action TEXT NOT NULL,
                actor TEXT NOT NULL,
                actor_vehicle TEXT NOT NULL,
                target TEXT,
                target_vehicle TEXT,
                raw TEXT NOT NULL,
                by_me INTEGER NOT NULL DEFAULT 0,
                on_me INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS events_match ON events(match_id);
            CREATE TABLE IF NOT EXISTS perf (
                vehicle_id TEXT PRIMARY KEY,
                vehicle_name TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                data TEXT NOT NULL
            );
            "#,
        )?;
        // Which map each sample was on (a plane in a ground battle moves to the
        // air map). Added after release, so older databases get the column here.
        let has_map: bool = db
            .prepare("SELECT 1 FROM pragma_table_info('samples') WHERE name = 'map'")?
            .exists([])?;
        if !has_map {
            db.execute("ALTER TABLE samples ADD COLUMN map TEXT", [])?;
        }
        // The highest BR seen against you and, when you set it, your lineup's own BR.
        for column in ["top_seen", "lineup_br"] {
            let has: bool = db.prepare("SELECT 1 FROM pragma_table_info('matches') WHERE name = ?1")?.exists([column])?;
            if !has {
                db.execute(&format!("ALTER TABLE matches ADD COLUMN {column} REAL"), [])?;
            }
        }
        db.execute_batch(
            r#"
            CREATE INDEX IF NOT EXISTS samples_map ON samples(map);
            CREATE TABLE IF NOT EXISTS maps (
                key TEXT PRIMARY KEY,
                name TEXT,
                frame TEXT NOT NULL,
                last_seen TEXT NOT NULL
            );
            "#,
        )?;
        // Close battles left open by a crash or the PC shutting down mid-battle.
        db.execute(
            "UPDATE matches SET ended_at = started_at,
                    duration_s = COALESCE((SELECT max(t) FROM samples s WHERE s.match_id = matches.id), 0)
             WHERE ended_at IS NULL",
            [],
        )?;
        Ok(Self { db })
    }

    pub fn start_match(&self, army: Option<&str>, player: &str) -> Result<i64> {
        self.db.execute(
            "INSERT INTO matches (started_at, army, player) VALUES (?1, ?2, ?3)",
            params![now(), army, player],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn end_match(&self, id: i64, duration_s: f64, tier_label: Option<&str>) -> Result<()> {
        self.db.execute(
            "UPDATE matches SET ended_at = ?2, duration_s = ?3, tier_label = ?4 WHERE id = ?1",
            params![id, now(), duration_s, tier_label],
        )?;
        Ok(())
    }

    /// What [`Recorder::by_br`] needs from a finished battle: the highest BR seen
    /// (`None` without a verdict) and the lineup BR set in Settings, if any.
    pub fn save_brs(&self, id: i64, top_seen: Option<f32>, lineup_br: Option<f32>) -> Result<()> {
        self.db.execute("UPDATE matches SET top_seen = ?2, lineup_br = ?3 WHERE id = ?1", params![id, top_seen, lineup_br])?;
        Ok(())
    }

    /// How often you were uptiered at each BR, by the highest BR you spawned in
    /// the battle (or the lineup BR you set). The lineup the app guesses is left
    /// out: a guess that is too high would hide uptiers.
    pub fn by_br(&self) -> Result<Vec<BrStat>> {
        let mut q = self.db.prepare(
            "SELECT army, COALESCE(lineup_br, (SELECT max(br) FROM match_vehicles v WHERE v.match_id = m.id)), top_seen, tier_label
             FROM matches m WHERE ended_at IS NOT NULL AND army IS NOT NULL",
        )?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, Option<String>>(3)?))
        })?;
        let mut out: Vec<BrStat> = vec![];
        for row in rows {
            let (army, br, top, label) = row?;
            let Some(br) = br.map(|b| (b * 10.0).round() / 10.0) else { continue };
            // Battles from before `top_seen` was kept only have the verdict's words.
            let Some(gap) = top.or_else(|| top_from_label(label.as_deref()?, br)).map(|t| t - br) else { continue };
            // More than +1.0 above what you spawned: your lineup had something higher, so its BR isn't known.
            if gap > 1.05 {
                continue;
            }
            let i = out.iter().position(|s| s.army == army && s.br == br).unwrap_or_else(|| {
                out.push(BrStat { army, br, battles: 0, uptiered: 0, full: 0 });
                out.len() - 1
            });
            out[i].battles += 1;
            out[i].uptiered += i64::from(gap > 0.05);
            out[i].full += i64::from(gap >= 0.95);
        }
        out.sort_by(|a, b| b.army.cmp(&a.army).then(a.br.total_cmp(&b.br)));
        Ok(out)
    }

    pub fn set_army(&self, id: i64, army: &str) -> Result<()> {
        self.db.execute("UPDATE matches SET army = ?2 WHERE id = ?1 AND army IS NULL", params![id, army])?;
        Ok(())
    }

    pub fn add_vehicle(&self, id: i64, vehicle_id: &str, name: &str, br: Option<f32>) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO match_vehicles (match_id, vehicle_id, vehicle_name, br) VALUES (?1, ?2, ?3, ?4)",
            params![id, vehicle_id, name, br],
        )?;
        Ok(())
    }

    /// Vehicle ids you took into your last `n` finished battles that included
    /// `vehicle_id`: your usual lineup around that vehicle.
    pub fn lineup_with(&self, vehicle_id: &str, n: usize) -> Result<Vec<String>> {
        let mut q = self.db.prepare(
            "SELECT DISTINCT vehicle_id FROM match_vehicles WHERE match_id IN (
                 SELECT v.match_id FROM match_vehicles v JOIN matches m ON m.id = v.match_id
                 WHERE v.vehicle_id = ?1 AND m.ended_at IS NOT NULL
                 ORDER BY v.match_id DESC LIMIT ?2)",
        )?;
        let rows = q.query_map(params![vehicle_id, n as i64], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    /// `map` is the key of the map the position is on (see [`crate::maps`]).
    pub fn add_sample(&self, id: i64, s: &Sample, map: Option<&str>) -> Result<()> {
        self.db.execute(
            "INSERT INTO samples (match_id, t, x, y, alt, tas, vy, ny, fuel, throttle, water, oil, energy, map)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![id, s.t, s.x, s.y, s.alt, s.tas, s.vy, s.ny, s.fuel, s.throttle, s.water, s.oil, s.energy, map],
        )?;
        Ok(())
    }

    /// Remember a map seen in battle. A known name is kept when none is given.
    pub fn save_map(&self, key: &str, frame: &MapFrame, name: Option<&str>) -> Result<()> {
        self.db.execute(
            "INSERT INTO maps (key, name, frame, last_seen) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(key) DO UPDATE SET name = COALESCE(excluded.name, maps.name), frame = excluded.frame, last_seen = excluded.last_seen",
            params![key, name, serde_json::to_string(frame)?, now()],
        )?;
        Ok(())
    }

    /// Every map you have position samples on, most recent first.
    pub fn maps(&self) -> Result<Vec<MapSummary>> {
        let mut q = self.db.prepare(
            r#"SELECT m.key, m.name, m.frame, m.last_seen, m.rowid,
                 (SELECT count(DISTINCT s.match_id) FROM samples s WHERE s.map = m.key),
                 COALESCE((SELECT count(*) FROM samples s WHERE s.map = m.key), 0)
               FROM maps m ORDER BY m.last_seen DESC, m.rowid DESC"#,
        )?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?, r.get::<_, i64>(6)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (key, name, frame, last_seen, number, battles, n) = row?;
            let Ok(frame) = serde_json::from_str::<MapFrame>(&frame) else { continue };
            if battles == 0 {
                continue;
            }
            let has_image = crate::maps::image_path(&key).is_some_and(|p| p.exists());
            // Samples are taken every 0.5 s.
            out.push(MapSummary { key, name, number, frame, battles, minutes: n as f64 * 0.5 / 60.0, last_seen, has_image });
        }
        Ok(out)
    }

    /// Where you drove or flew on one map, and where your kills and deaths were.
    /// A kill or death is placed at your nearest position sample on that map
    /// within 4 s of the kill-feed line.
    pub fn heat(&self, key: &str) -> Result<Option<Heat>> {
        let Some(map) = self.maps()?.into_iter().find(|m| m.key == key) else { return Ok(None) };
        let mut q = self.db.prepare("SELECT x, y FROM samples WHERE map = ?1 AND x IS NOT NULL AND y IS NOT NULL")?;
        let pts = q.query_map([key], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        let cells = heat_cells(pts.into_iter());
        let mut near = self.db.prepare(
            "SELECT x, y FROM samples WHERE match_id = ?1 AND map = ?2 AND x IS NOT NULL AND y IS NOT NULL
               AND t > ?3 - 4 AND t < ?3 + 4 ORDER BY abs(t - ?3) LIMIT 1",
        )?;
        let mut place = |who: &str| -> Result<Vec<[f64; 2]>> {
            let sql = format!(
                "SELECT match_id, t FROM events WHERE {who} = 1 AND action IN ('destroyed','shot_down')
                   AND match_id IN (SELECT DISTINCT match_id FROM samples WHERE map = ?1)"
            );
            let mut q = self.db.prepare(&sql)?;
            let evs = q.query_map([key], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
            let mut out = Vec::new();
            for (m, t) in evs {
                if let Some(p) = near.query_row(params![m, key, t], |r| Ok([r.get::<_, f64>(0)?, r.get::<_, f64>(1)?])).optional()? {
                    out.push(p);
                }
            }
            Ok(out)
        };
        let (kills, deaths) = (place("by_me")?, place("on_me")?);
        Ok(Some(Heat { map, cells, n: crate::maps::HEAT_N, kills, deaths }))
    }

    pub fn add_event(&self, id: i64, t: f64, ev: &FeedEvent, raw: &str, by_me: bool, on_me: bool) -> Result<()> {
        let action = serde_json::to_value(ev.action)?.as_str().unwrap_or("").to_string();
        self.db.execute(
            "INSERT INTO events (match_id, t, action, actor, actor_vehicle, target, target_vehicle, raw, by_me, on_me)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                t,
                action,
                ev.actor.player,
                ev.actor.vehicle,
                ev.target.as_ref().map(|x| x.player.clone()).or(ev.ai_target.clone()),
                ev.target.as_ref().map(|x| x.vehicle.clone()),
                raw,
                by_me as i64,
                on_me as i64
            ],
        )?;
        Ok(())
    }

    pub fn matches(&self, limit: i64) -> Result<Vec<MatchRow>> {
        let mut q = self.db.prepare(
            r#"SELECT m.id, m.started_at, m.ended_at, m.duration_s, m.army, m.tier_label,
                 COALESCE((SELECT group_concat(vehicle_name, ', ') FROM match_vehicles v WHERE v.match_id = m.id), ''),
                 (SELECT count(*) FROM events e WHERE e.match_id = m.id AND e.by_me = 1 AND e.action IN ('destroyed','shot_down')),
                 (SELECT count(*) FROM events e WHERE e.match_id = m.id AND e.on_me = 1 AND e.action IN ('destroyed','shot_down'))
               FROM matches m ORDER BY m.id DESC LIMIT ?1"#,
        )?;
        let rows = q.query_map([limit], |r| {
            Ok(MatchRow {
                id: r.get(0)?,
                started_at: r.get(1)?,
                ended_at: r.get(2)?,
                duration_s: r.get(3)?,
                army: r.get(4)?,
                tier_label: r.get(5)?,
                vehicles: r.get(6)?,
                kills: r.get(7)?,
                deaths: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn match_row(&self, id: i64) -> Result<Option<MatchRow>> {
        Ok(self.matches(10_000)?.into_iter().find(|m| m.id == id))
    }

    pub fn samples(&self, id: i64) -> Result<Vec<Sample>> {
        let mut q = self.db.prepare(
            "SELECT t, x, y, alt, tas, vy, ny, fuel, throttle, water, oil, energy FROM samples WHERE match_id = ?1 ORDER BY t",
        )?;
        let rows = q.query_map([id], |r| {
            Ok(Sample {
                t: r.get(0)?,
                x: r.get(1)?,
                y: r.get(2)?,
                alt: r.get(3)?,
                tas: r.get(4)?,
                vy: r.get(5)?,
                ny: r.get(6)?,
                fuel: r.get(7)?,
                throttle: r.get(8)?,
                water: r.get(9)?,
                oil: r.get(10)?,
                energy: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn events(&self, id: i64) -> Result<Vec<EventRow>> {
        let mut q = self.db.prepare(
            "SELECT t, action, actor, actor_vehicle, target, target_vehicle, raw, by_me, on_me FROM events WHERE match_id = ?1 ORDER BY t",
        )?;
        let rows = q.query_map([id], |r| {
            Ok(EventRow {
                t: r.get(0)?,
                action: r.get(1)?,
                actor: r.get(2)?,
                actor_vehicle: r.get(3)?,
                target: r.get(4)?,
                target_vehicle: r.get(5)?,
                raw: r.get(6)?,
                by_me: r.get::<_, i64>(7)? != 0,
                on_me: r.get::<_, i64>(8)? != 0,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn stats(&self) -> Result<Stats> {
        let (matches, total_s): (i64, f64) = self.db.query_row(
            "SELECT count(*), COALESCE(sum(duration_s), 0) FROM matches WHERE ended_at IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let kills: i64 = self.db.query_row(
            "SELECT count(*) FROM events WHERE by_me = 1 AND action IN ('destroyed','shot_down')",
            [],
            |r| r.get(0),
        )?;
        let deaths: i64 = self.db.query_row(
            "SELECT count(*) FROM events WHERE on_me = 1 AND action IN ('destroyed','shot_down')",
            [],
            |r| r.get(0),
        )?;

        let mut q = self.db.prepare(
            r#"WITH k AS (SELECT actor_vehicle v, count(*) n FROM events WHERE by_me = 1 AND action IN ('destroyed','shot_down') GROUP BY 1),
                    d AS (SELECT target_vehicle v, count(*) n FROM events WHERE on_me = 1 AND action IN ('destroyed','shot_down') GROUP BY 1),
                    m AS (SELECT vehicle_name v, count(DISTINCT match_id) n FROM match_vehicles GROUP BY 1),
                    names AS (SELECT v FROM k UNION SELECT v FROM d UNION SELECT v FROM m)
               SELECT names.v, COALESCE(m.n, 0), COALESCE(k.n, 0), COALESCE(d.n, 0)
               FROM names LEFT JOIN k ON k.v = names.v LEFT JOIN d ON d.v = names.v LEFT JOIN m ON m.v = names.v
               WHERE names.v IS NOT NULL
               ORDER BY COALESCE(k.n, 0) DESC, COALESCE(m.n, 0) DESC"#,
        )?;
        let per_vehicle = q
            .query_map([], |r| {
                let kills: i64 = r.get(2)?;
                let deaths: i64 = r.get(3)?;
                Ok(VehicleStat {
                    vehicle: r.get(0)?,
                    matches: r.get(1)?,
                    kills,
                    deaths,
                    kd: if deaths == 0 { kills as f64 } else { kills as f64 / deaths as f64 },
                })
            })?
            .collect::<Result<_, _>>()?;

        let killers = |sql: &str| -> Result<Vec<Killer>> {
            let mut q = self.db.prepare(sql)?;
            let v = q
                .query_map([], |r| Ok(Killer { name: r.get(0)?, count: r.get(1)?, vehicle: r.get(2)? }))?
                .collect::<Result<_, _>>()?;
            Ok(v)
        };
        let top_killers = killers(
            r#"SELECT actor, count(*) c,
                 (SELECT e2.actor_vehicle FROM events e2 WHERE e2.actor = e.actor AND e2.on_me = 1 GROUP BY 1 ORDER BY count(*) DESC LIMIT 1)
               FROM events e WHERE on_me = 1 AND action IN ('destroyed','shot_down')
               GROUP BY actor ORDER BY c DESC LIMIT 15"#,
        )?;
        let top_killer_vehicles = killers(
            r#"SELECT actor_vehicle, count(*) c, NULL FROM events
               WHERE on_me = 1 AND action IN ('destroyed','shot_down')
               GROUP BY 1 ORDER BY c DESC LIMIT 15"#,
        )?;
        let victims_vehicles = killers(
            r#"SELECT target_vehicle, count(*) c, NULL FROM events
               WHERE by_me = 1 AND action IN ('destroyed','shot_down') AND target_vehicle IS NOT NULL
               GROUP BY 1 ORDER BY c DESC LIMIT 15"#,
        )?;

        Ok(Stats {
            matches,
            total_minutes: total_s / 60.0,
            kills,
            deaths,
            per_vehicle,
            top_killers,
            top_killer_vehicles,
            victims_vehicles,
            by_br: self.by_br()?,
        })
    }

    pub fn save_perf(&self, vehicle_id: &str, vehicle_name: &str, data: &serde_json::Value) -> Result<()> {
        self.db.execute(
            "INSERT INTO perf (vehicle_id, vehicle_name, updated_at, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(vehicle_id) DO UPDATE SET vehicle_name = excluded.vehicle_name, updated_at = excluded.updated_at, data = excluded.data",
            params![vehicle_id, vehicle_name, now(), data.to_string()],
        )?;
        Ok(())
    }

    pub fn load_perf(&self, vehicle_id: &str) -> Result<Option<serde_json::Value>> {
        let s: Option<String> = self
            .db
            .query_row("SELECT data FROM perf WHERE vehicle_id = ?1", [vehicle_id], |r| r.get(0))
            .optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn all_perf(&self) -> Result<Vec<serde_json::Value>> {
        let mut q = self.db.prepare("SELECT vehicle_id, vehicle_name, updated_at, data FROM perf ORDER BY updated_at DESC")?;
        let rows = q.query_map([], |r| {
            let data: String = r.get(3)?;
            Ok(serde_json::json!({
                "vehicle_id": r.get::<_, String>(0)?,
                "vehicle_name": r.get::<_, String>(1)?,
                "updated_at": r.get::<_, String>(2)?,
                "data": serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default(),
            }))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn delete_match(&self, id: i64) -> Result<()> {
        for t in ["samples", "events", "match_vehicles"] {
            self.db.execute(&format!("DELETE FROM {t} WHERE match_id = ?1"), [id])?;
        }
        self.db.execute("DELETE FROM matches WHERE id = ?1", [id])?;
        Ok(())
    }
}

/// The highest BR seen, read back from a stored verdict. "None above" a BR higher
/// than yours doesn't say whether anything was above you, so that gives nothing.
fn top_from_label(label: &str, br: f64) -> Option<f64> {
    let after = |mark: &str| -> Option<f64> {
        let rest = label.split_once(mark)?.1.trim_start_matches(['≥', ' ']);
        rest.split(|c: char| !c.is_ascii_digit() && c != '.').next()?.parse().ok()
    };
    if label.starts_with("Likely") {
        return after("none above ").filter(|top| *top <= br + 0.05);
    }
    after("match top ")
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::killfeed::parse;

    #[test]
    fn stats_roundtrip() {
        let r = Recorder::in_memory().unwrap();
        let m = r.start_match(Some("air"), "Carlos").unwrap();
        r.add_vehicle(m, "p-51d-5", "P-51D-5", Some(4.0)).unwrap();
        let k = parse("Carlos (P-51D-5) shot down Hans (Bf 109 G-6)").unwrap();
        r.add_event(m, 10.0, &k, "x", true, false).unwrap();
        let d = parse("Ivan (Yak-3) shot down Carlos (P-51D-5)").unwrap();
        r.add_event(m, 20.0, &d, "y", false, true).unwrap();
        r.end_match(m, 120.0, Some("Uptier")).unwrap();
        let s = r.stats().unwrap();
        assert_eq!((s.kills, s.deaths, s.matches), (1, 1, 1));
        let p = s.per_vehicle.iter().find(|v| v.vehicle == "P-51D-5").unwrap();
        assert_eq!((p.kills, p.deaths, p.matches), (1, 1, 1));
        assert_eq!(s.top_killers[0].name, "Ivan");
        assert_eq!(s.top_killers[0].vehicle.as_deref(), Some("Yak-3"));
        let rows = r.matches(10).unwrap();
        assert_eq!(rows[0].kills, 1);
        assert_eq!(rows[0].vehicles, "P-51D-5");
    }

    #[test]
    fn counts_uptiers_by_the_br_you_played() {
        let r = Recorder::in_memory().unwrap();
        let battle = |brs: &[f32], label: &str, seen: Option<(Option<f32>, Option<f32>)>| {
            let m = r.start_match(Some("tank"), "Carlos").unwrap();
            for br in brs {
                r.add_vehicle(m, &format!("v{br}"), "V", Some(*br)).unwrap();
            }
            r.end_match(m, 300.0, Some(label)).unwrap();
            if let Some((top, lineup)) = seen {
                r.save_brs(m, top, lineup).unwrap();
            }
        };
        // Older battles: only the words of the verdict.
        battle(&[9.7, 9.0], "Full uptier: +1.0 (match top 10.7)", None);
        battle(&[9.7], "Uptier: at least +0.3 (match top ≥ 10.0)", None);
        battle(&[9.7], "Likely downtier: 40 vehicles seen, none above 9.7", None);
        // The verdict used a guessed 10.3 lineup: a top of 10.7 was a full uptier for
        // a 9.7, and "none above 10.3" says nothing about 9.7.
        battle(&[9.7], "Uptier: at least +0.4 (match top ≥ 10.7)", None);
        battle(&[9.7], "Likely downtier: 40 vehicles seen, none above 10.3", None);
        battle(&[9.7], "Too early: 2 vehicle(s) seen, none above 9.7", None);
        battle(&[6.0], "Full uptier: +1.0 (match top 9.7) — your lineup BR must be ≥ 8.7", None);
        // Newer ones keep the numbers, and a lineup BR set in Settings counts.
        battle(&[9.7], "Likely downtier: 40 vehicles seen, none above 10.3", Some((Some(10.0), None)));
        battle(&[9.7], "Likely top tier: 9 vehicles seen, none above 10.3", Some((Some(10.3), Some(10.3))));
        let at = |br, battles, uptiered, full| BrStat { army: "tank".into(), br, battles, uptiered, full };
        assert_eq!(r.by_br().unwrap(), [at(9.7, 5, 4, 2), at(10.3, 1, 0, 0)]);
    }

    #[test]
    fn learns_lineup_from_recent_finished_battles() {
        let r = Recorder::in_memory().unwrap();
        let battle = |vehicles: &[&str], finished: bool| {
            let m = r.start_match(Some("tank"), "Carlos").unwrap();
            for v in vehicles {
                r.add_vehicle(m, v, v, None).unwrap();
            }
            if finished {
                r.end_match(m, 300.0, None).unwrap();
            }
        };
        battle(&["old_a", "leo1"], true);
        battle(&["leo1", "tam"], true);
        battle(&["gepard", "jet"], true); // other lineup
        battle(&["leo1", "leo2"], false); // the battle running now: ignored
        let mut l = r.lineup_with("leo1", 1).unwrap();
        l.sort();
        assert_eq!(l, ["leo1", "tam"]);
        let mut l = r.lineup_with("leo1", 3).unwrap();
        l.sort();
        assert_eq!(l, ["leo1", "old_a", "tam"]);
        assert!(r.lineup_with("unknown", 3).unwrap().is_empty());
    }

    #[test]
    fn heat_places_kills_and_deaths_on_their_map_only() {
        let r = Recorder::in_memory().unwrap();
        let frame = MapFrame { map_min: [0.0, 0.0], map_max: [2048.0, 2048.0], grid_zero: Some([124.0, 1924.0]), grid_steps: Some([250.0, 250.0]), grid_size: Some([1800.0, 1800.0]) };
        r.save_map("00000000000000aa", &frame, None).unwrap();
        r.save_map("00000000000000aa", &frame, Some("Hollow Ford")).unwrap();
        r.save_map("00000000000000aa", &frame, None).unwrap(); // keeps the name
        let m = r.start_match(Some("tank"), "Carlos").unwrap();
        let at = |t: f64, x: f64, y: f64| Sample { t, x: Some(x), y: Some(y), alt: None, tas: None, vy: None, ny: None, fuel: None, throttle: None, water: None, oil: None, energy: None };
        r.add_sample(m, &at(9.5, 0.25, 0.75), Some("00000000000000aa")).unwrap();
        r.add_sample(m, &at(19.0, 0.5, 0.5), Some("00000000000000aa")).unwrap();
        // Later in a plane, on the air map: not part of this map's heat.
        r.add_sample(m, &at(60.0, 0.9, 0.1), Some("00000000000000bb")).unwrap();
        r.add_event(m, 10.0, &parse("Carlos (Pz.IV H) destroyed Hans (M4A1)").unwrap(), "k", true, false).unwrap();
        r.add_event(m, 20.0, &parse("Ivan (T-34) destroyed Carlos (Pz.IV H)").unwrap(), "d", false, true).unwrap();
        r.add_event(m, 61.0, &parse("Carlos (P-51D-5) shot down Ivan (Yak-3)").unwrap(), "k2", true, false).unwrap();
        let maps = r.maps().unwrap();
        assert_eq!(maps.len(), 1, "the air map has no saved frame, so it is not listed");
        assert_eq!(maps[0].name.as_deref(), Some("Hollow Ford"));
        assert_eq!(maps[0].battles, 1);
        let h = r.heat("00000000000000aa").unwrap().unwrap();
        assert_eq!(h.cells.iter().sum::<u32>(), 2);
        assert_eq!(h.kills, vec![[0.25, 0.75]]);
        assert_eq!(h.deaths, vec![[0.5, 0.5]]);
        assert!(r.heat("00000000000000cc").unwrap().is_none());
    }
}

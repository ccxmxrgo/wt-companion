//! SQLite flight recorder + personal stats + test-flight performance table.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::config::strip_tag;
use crate::killfeed::{short_for, tidy, FeedEvent};
use crate::maps::{heat_cells, top_squares, Heat, MapFrame, MapSummary};
use crate::nations::Outing;

pub struct Recorder {
    pub(crate) db: Connection,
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
    /// "won" or "lost": as you marked it, or as the game's replay or its server says.
    pub result: Option<String>,
    /// "you", "replay" or "server".
    pub result_from: Option<String>,
    /// It has no result yet, and the game's server may still tell.
    pub open: bool,
    /// Medals you got.
    pub medals: i64,
    /// The place it was on, and its name ("Map 12" while it has none).
    pub map: Option<String>,
    pub map_name: Option<String>,
}

/// A finished battle without a result, which the game's server could still tell.
const OPEN: &str = "(session IS NOT NULL AND silent IS NULL AND result IS NULL AND result_from IS NULL AND ended_at IS NOT NULL)";

/// A battle on the game's server.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub number: u64,
    /// Your team in it.
    pub team: i64,
    /// Seconds since 1970.
    pub started: i64,
    /// How long you were in it.
    pub played_s: f64,
}

/// See [`Recorder::past_lineup`].
#[derive(Debug, Clone, PartialEq)]
pub struct PastLineup {
    /// Vehicle ids, in lower case.
    pub vehicles: Vec<String>,
    /// Seen shortly before, and not in the last one.
    pub maybe: Vec<String>,
    /// The BR the game gave it, when a replay said so.
    pub br: Option<f32>,
    /// When that battle ended (seconds since 1970).
    pub ended: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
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
    /// Key of the map the position is on (see [`crate::maps`]).
    pub map: Option<String>,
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
    /// Every battle at this BR, and how they went.
    pub played: i64,
    pub kills: i64,
    pub deaths: i64,
    pub won: i64,
    pub lost: i64,
    /// Those with a verdict.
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

/// A row of `maps`.
pub(crate) struct MapRow {
    pub(crate) key: String,
    name: Option<String>,
    pub(crate) frame: MapFrame,
    last_seen: String,
    number: i64,
    my_name: Option<String>,
    note: Option<String>,
    picture: Option<String>,
}

impl MapRow {
    /// Your name for it comes first.
    fn label(&self) -> Option<&str> {
        self.my_name.as_deref().or(self.name.as_deref())
    }
}

/// What counts as your kill and your death, everywhere the same as on the Live tab:
/// players only (an AI target has no vehicle in the feed), and a crash is a death.
/// The drones don't count either way (see [`crate::killfeed::DRONES`]).
const MY_KILL: &str = "(by_me = 1 AND on_me = 0 AND action IN ('destroyed','shot_down') AND target_vehicle IS NOT NULL
    AND target_vehicle NOT IN ('Recon Micro','UAV Raven''s Eye','MQ-1','Orion','Wing Loong I'))";
const MY_DEATH: &str = "((on_me = 1 AND action IN ('destroyed','shot_down')
        AND ifnull(target_vehicle, '') NOT IN ('Recon Micro','UAV Raven''s Eye','MQ-1','Orion','Wing Loong I'))
    OR (by_me = 1 AND action IN ('crashed','wrecked')
        AND actor_vehicle NOT IN ('Recon Micro','UAV Raven''s Eye','MQ-1','Orion','Wing Loong I')))";

/// Your totals leave out the battle that is still on, like every list of battles does.
const DONE: &str = "match_id IN (SELECT id FROM matches WHERE ended_at IS NOT NULL)";

/// The map a battle was on. A plane in a ground battle moves to the air map, so there
/// the map you drove on counts first (only aircraft have an altitude), then the one
/// you were on longest.
pub(crate) const MAIN_MAP: &str = "SELECT s.map FROM samples s WHERE s.match_id = matches.id AND s.map IS NOT NULL
    GROUP BY s.map ORDER BY sum(s.alt IS NULL) DESC, count(*) DESC LIMIT 1";

/// `column` is a name and a type. Databases from before it was added get it here.
pub(crate) fn add_column(db: &Connection, table: &str, column: &str) -> Result<()> {
    let name = column.split(' ').next().unwrap_or(column);
    let has: bool = db.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?.exists([table, name])?;
    if !has {
        db.execute(&format!("ALTER TABLE {table} ADD COLUMN {column}"), [])?;
    }
    Ok(())
}

impl Recorder {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let r = Self::init(Connection::open(path)?)?;
        r.repair()?;
        // Before anything asks for a map: places are told apart by their pictures.
        r.learn_pictures()?;
        Ok(r)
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
        add_column(&db, "samples", "map TEXT")?;
        // The highest BR seen against you and, when you set it, your lineup's own BR.
        // Won or lost and who said so ("you", also when you took the mark off, or
        // "replay" or "server"), the last thing the game's mission status said, and the map most of
        // the battle was on. From the replay: your lineup (vehicle ids, with commas), its
        // BR, the highest BR in the battle and, when it didn't say who won, the battle's
        // number on the game's server and your team; `silent`: the server doesn't say either.
        for column in ["top_seen REAL", "lineup_br REAL", "result TEXT", "result_from TEXT", "game_status TEXT", "map TEXT", "lineup TEXT", "real_br REAL", "real_top REAL", "session INTEGER", "team INTEGER", "silent INTEGER"] {
            add_column(&db, "matches", column)?;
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
        // Your own name and note for a map, and the fingerprint of its picture.
        for column in ["my_name TEXT", "note TEXT", "picture TEXT"] {
            add_column(&db, "maps", column)?;
        }
        // Close battles left open by a crash or the PC shutting down mid-battle.
        db.execute(
            "UPDATE matches SET ended_at = started_at,
                    duration_s = COALESCE((SELECT max(t) FROM samples s WHERE s.match_id = matches.id), 0)
             WHERE ended_at IS NULL",
            [],
        )?;
        // Battles from before the map was kept with them.
        db.execute(
            &format!("UPDATE matches SET map = ({MAIN_MAP}) WHERE map IS NULL AND id IN (SELECT DISTINCT match_id FROM samples WHERE map IS NOT NULL)"),
            [],
        )?;
        Ok(Self { db })
    }

    /// Take back the kill feed recorded so far: it was the battle before's.
    pub fn clear_events(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM events WHERE match_id = ?1", [id])?;
        Ok(())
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
            &format!("UPDATE matches SET ended_at = ?2, duration_s = ?3, tier_label = ?4, map = ({MAIN_MAP}) WHERE id = ?1"),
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

    /// How your battles went at each BR, and how often you were uptiered there: by what
    /// the replay says, else by the lineup BR you set or the highest BR you spawned. The
    /// lineup the app guesses is left out: a guess that is too high would hide uptiers.
    pub fn by_br(&self) -> Result<Vec<BrStat>> {
        let mut q = self.db.prepare(&format!(
            "SELECT army, COALESCE(real_br, lineup_br, (SELECT max(br) FROM match_vehicles v WHERE v.match_id = m.id)), COALESCE(real_top, top_seen), tier_label, result,
                 (SELECT count(*) FROM events e WHERE e.match_id = m.id AND {MY_KILL}),
                 (SELECT count(*) FROM events e WHERE e.match_id = m.id AND {MY_DEATH})
             FROM matches m WHERE ended_at IS NOT NULL AND army IS NOT NULL",
        ))?;
        let mut rows = q.query([])?;
        let mut out: Vec<BrStat> = vec![];
        while let Some(r) = rows.next()? {
            let (army, br, top): (String, Option<f64>, Option<f64>) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let (label, result): (Option<String>, Option<String>) = (r.get(3)?, r.get(4)?);
            let Some(br) = br.map(|b| (b * 10.0).round() / 10.0) else { continue };
            // Battles from before `top_seen` was kept only have the verdict's words.
            let gap = top.or_else(|| top_from_label(label.as_deref()?, br)).map(|t| t - br);
            // More than +1.0 above what you spawned: your lineup had something higher, so its BR isn't known.
            if gap.is_some_and(|g| g > 1.05) {
                continue;
            }
            let i = out.iter().position(|s| s.army == army && s.br == br).unwrap_or_else(|| {
                out.push(BrStat { army, br, played: 0, kills: 0, deaths: 0, won: 0, lost: 0, battles: 0, uptiered: 0, full: 0 });
                out.len() - 1
            });
            let s = &mut out[i];
            s.played += 1;
            s.kills += r.get::<_, i64>(5)?;
            s.deaths += r.get::<_, i64>(6)?;
            s.won += i64::from(result.as_deref() == Some("won"));
            s.lost += i64::from(result.as_deref() == Some("lost"));
            let Some(gap) = gap else { continue };
            s.battles += 1;
            s.uptiered += i64::from(gap > 0.05);
            s.full += i64::from(gap >= 0.95);
        }
        out.sort_by(|a, b| b.army.cmp(&a.army).then(a.br.total_cmp(&b.br)));
        Ok(out)
    }

    /// Every finished battle with what you took, drove, killed and lost, oldest first.
    pub fn outings(&self) -> Result<Vec<Outing>> {
        let mut q = self.db.prepare("SELECT id, army, lineup, real_br, result FROM matches WHERE ended_at IS NOT NULL ORDER BY id")?;
        let mut out: Vec<(i64, Outing)> = q
            .query_map([], |r| {
                let (lineup, result): (Option<String>, Option<String>) = (r.get(2)?, r.get(4)?);
                let lineup = lineup.map(|l| l.split(',').filter(|v| !v.is_empty()).map(str::to_string).collect::<Vec<_>>()).filter(|l| !l.is_empty());
                let o = Outing { army: r.get(1)?, lineup, br: r.get(3)?, won: result.map(|x| x == "won"), ..Default::default() };
                Ok((r.get(0)?, o))
            })?
            .collect::<Result<_, _>>()?;
        let at = |out: &[(i64, Outing)], id: i64| out.binary_search_by_key(&id, |b| b.0).ok();
        let mut q = self.db.prepare("SELECT match_id, vehicle_id, vehicle_name FROM match_vehicles ORDER BY rowid")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            if let Some(i) = at(&out, r.get(0)?) {
                out[i].1.spawned.push((r.get(1)?, r.get(2)?));
            }
        }
        let mut q = self.db.prepare(&format!(
            "SELECT match_id, CASE WHEN {MY_DEATH} AND on_me = 1 THEN target_vehicle ELSE actor_vehicle END, {MY_KILL} FROM events WHERE {MY_KILL} OR {MY_DEATH}",
        ))?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            if let (Some(i), Some(name)) = (at(&out, r.get(0)?), r.get::<_, Option<String>>(1)?) {
                out[i].1.marks.push((name, r.get(2)?));
            }
        }
        Ok(out.into_iter().map(|b| b.1).collect())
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

    /// The last battle of this kind with one of these vehicles in the lineup. Where no
    /// replay said what the lineup was, it's what you spawned, and the two battles
    /// before it say what else there may be.
    pub fn past_lineup(&self, army: &str, vehicles: &[&str]) -> Result<Option<PastLineup>> {
        let mut q = self.db.prepare(
            "SELECT lineup, real_br, CAST(strftime('%s', ended_at) AS INTEGER),
                 (SELECT group_concat(vehicle_id) FROM match_vehicles v WHERE v.match_id = matches.id)
             FROM matches WHERE army = ?1 AND ended_at IS NOT NULL ORDER BY id DESC LIMIT 500",
        )?;
        let id = |v: &str| v.rsplit('/').next().unwrap_or(v).to_lowercase();
        let mine: Vec<String> = vehicles.iter().map(|v| id(v)).collect();
        let mut rows = q.query([army])?;
        let mut found: Option<PastLineup> = None;
        let mut guessed = 0;
        while let Some(r) = rows.next()? {
            let (lineup, spawned): (Option<String>, Option<String>) = (r.get(0)?, r.get(3)?);
            let known = lineup.is_some();
            let took: Vec<String> = lineup.or(spawned).unwrap_or_default().split(',').filter(|v| !v.is_empty()).map(id).collect();
            if !took.iter().any(|v| mine.contains(v)) {
                continue;
            }
            match &mut found {
                None => found = Some(PastLineup { vehicles: took, maybe: vec![], br: r.get(1)?, ended: r.get(2)? }),
                Some(f) => {
                    let new = took.into_iter().filter(|v| !f.vehicles.contains(v) && !f.maybe.contains(v)).collect::<Vec<_>>();
                    f.maybe.extend(new);
                }
            }
            guessed += 1;
            if known || guessed == 3 {
                break;
            }
        }
        Ok(found)
    }

    /// How often this vehicle got you, in every battle so far.
    pub fn deaths_to(&self, vehicle: &str) -> Result<u32> {
        let sql = format!("SELECT count(*) FROM events WHERE on_me = 1 AND by_me = 0 AND actor_vehicle = ?1 AND {MY_DEATH}");
        Ok(self.db.query_row(&sql, [vehicle], |r| r.get(0))?)
    }

    pub fn add_sample(&self, id: i64, s: &Sample) -> Result<()> {
        self.db.execute(
            "INSERT INTO samples (match_id, t, x, y, alt, tas, vy, ny, fuel, throttle, water, oil, energy, map)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![id, s.t, s.x, s.y, s.alt, s.tas, s.vy, s.ny, s.fuel, s.throttle, s.water, s.oil, s.energy, s.map],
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

    /// Every place you have position samples on, most recent first. The same map in
    /// another mode has other zones and so another key; keys that share a picture or
    /// a name are one place, listed under the key seen last.
    pub fn maps(&self) -> Result<Vec<MapSummary>> {
        self.maps_before(None)
    }

    /// `before`: only count battles before this one (the one on screen).
    fn maps_before(&self, before: Option<i64>) -> Result<Vec<MapSummary>> {
        let before = before.unwrap_or(i64::MAX);
        let mut played: HashMap<String, (HashSet<i64>, i64)> = HashMap::new();
        let mut q = self.db.prepare("SELECT map, match_id, count(*) FROM samples WHERE map IS NOT NULL AND match_id < ?1 GROUP BY map, match_id")?;
        for row in q.query_map([before], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))? {
            let (key, id, n) = row?;
            let p = played.entry(key).or_default();
            p.0.insert(id);
            p.1 += n;
        }
        let mut q = self.db.prepare("SELECT id, result FROM matches WHERE result IS NOT NULL")?;
        let results = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<HashMap<_, _>, _>>()?;
        let mut out = Vec::new();
        for place in self.places()? {
            let (mut battles, mut n) = (HashSet::new(), 0);
            for m in &place {
                if let Some((ids, samples)) = played.get(&m.key) {
                    battles.extend(ids);
                    n += samples;
                }
            }
            if battles.is_empty() {
                continue;
            }
            let picture = |m: &&MapRow| crate::maps::image_path(&m.key).is_some_and(|p| p.exists());
            let shown = place.iter().filter(|m| played.contains_key(&m.key)).find(picture).or(place.iter().find(|m| played.contains_key(&m.key))).unwrap_or(&place[0]);
            let count = |what: &str| battles.iter().filter(|id| results.get(id).is_some_and(|r| r == what)).count() as i64;
            let mine = place.iter().find_map(|m| m.my_name.clone());
            out.push(MapSummary {
                key: shown.key.clone(),
                named_by_you: mine.is_some(),
                name: mine.or_else(|| place.iter().find_map(|m| m.name.clone())),
                note: place.iter().find_map(|m| m.note.clone()).unwrap_or_default(),
                number: place.iter().map(|m| m.number).min().unwrap_or(0),
                frame: shown.frame.clone(),
                battles: battles.len() as i64,
                // Samples are taken every 0.5 s.
                minutes: n as f64 * 0.5 / 60.0,
                last_seen: place[0].last_seen.clone(),
                has_image: picture(&shown),
                won: count("won"),
                lost: count("lost"),
            });
        }
        Ok(out)
    }

    /// The picture saved for this map can't be right: a map of another size has the
    /// very same one. The game hands out the last map's picture while a new one loads.
    pub fn picture_is_doubtful(&self, key: &str) -> Result<bool> {
        let rows = self.places()?;
        let all = || rows.iter().flatten();
        let Some(m) = all().find(|m| m.key == key).filter(|m| m.picture.is_some()) else { return Ok(false) };
        Ok(all().any(|o| o.picture == m.picture && (o.frame.map_min != m.frame.map_min || o.frame.map_max != m.frame.map_max)))
    }

    pub fn set_picture(&self, key: &str, picture: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE maps SET picture = ?2 WHERE key = ?1", params![key, picture])?;
        Ok(())
    }

    /// Fingerprint the saved map pictures that have none yet.
    fn learn_pictures(&self) -> Result<()> {
        let mut q = self.db.prepare("SELECT key FROM maps WHERE picture IS NULL")?;
        let keys = q.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        for key in keys {
            let bytes = crate::maps::image_path(&key).and_then(|p| std::fs::read(p).ok());
            if let Some(id) = bytes.and_then(|b| crate::maps::picture_id(&b)) {
                self.db.execute("UPDATE maps SET picture = ?2 WHERE key = ?1", params![key, id])?;
            }
        }
        Ok(())
    }

    /// Map keys grouped by place, each group and the list newest first.
    pub(crate) fn places(&self) -> Result<Vec<Vec<MapRow>>> {
        let mut q = self.db.prepare(
            "SELECT key, name, frame, last_seen, rowid, my_name, note, picture FROM maps ORDER BY last_seen DESC, rowid DESC",
        )?;
        let rows = q.query_map([], |r| {
            let text = |i: usize| -> rusqlite::Result<Option<String>> { Ok(r.get::<_, Option<String>>(i)?.filter(|s| !s.is_empty())) };
            Ok((r.get::<_, String>(2)?, MapRow {
                key: r.get(0)?,
                name: text(1)?,
                frame: MapFrame::default(),
                last_seen: r.get(3)?,
                number: r.get(4)?,
                my_name: text(5)?,
                note: text(6)?,
                picture: text(7)?,
            }))
        })?;
        let mut out: Vec<Vec<MapRow>> = vec![];
        for row in rows {
            let (frame, mut m) = row?;
            let Ok(frame) = serde_json::from_str(&frame) else { continue };
            m.frame = frame;
            // The picture is also told apart by its size on the ground: the game can
            // still hand out the last map's picture while a new one loads.
            let same = |o: &MapRow| {
                o.frame.map_min == m.frame.map_min
                    && o.frame.map_max == m.frame.map_max
                    && ((o.picture.is_some() && o.picture == m.picture) || (o.label().is_some() && o.label() == m.label()))
            };
            let mut home: Vec<usize> = (0..out.len()).filter(|i| out[*i].iter().any(same)).collect();
            match home.first().copied() {
                None => out.push(vec![m]),
                Some(first) => {
                    out[first].push(m);
                    // This one is the link between groups that didn't know each other.
                    while home.len() > 1 {
                        let moved = out.remove(home.pop().unwrap_or(first));
                        out[first].extend(moved);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Every key of the place `key` belongs to, itself first.
    fn place_keys(&self, key: &str) -> Result<Vec<String>> {
        let mut keys = vec![key.to_string()];
        if let Some(p) = self.places()?.into_iter().find(|p| p.iter().any(|m| m.key == key)) {
            keys.extend(p.into_iter().map(|m| m.key).filter(|k| k != key));
        }
        Ok(keys)
    }

    /// Give a place your own name or note. An empty text takes it away again.
    pub fn describe_map(&self, key: &str, name: Option<&str>, note: Option<&str>) -> Result<()> {
        let keys = self.place_keys(key)?;
        for (column, text) in [("my_name", name), ("note", note)] {
            let Some(text) = text else { continue };
            for k in &keys {
                self.db.execute(&format!("UPDATE maps SET {column} = NULL WHERE key = ?1"), [k])?;
            }
            self.db.execute(&format!("UPDATE maps SET {column} = NULLIF(?2, '') WHERE key = ?1"), params![key, text.trim()])?;
        }
        Ok(())
    }

    /// A name the app worked out by itself; one that is already there stays.
    pub fn found_name(&self, key: &str, name: &str) -> Result<()> {
        self.db.execute("UPDATE maps SET name = ?2 WHERE key = ?1 AND name IS NULL", params![key, name])?;
        Ok(())
    }

    /// Where you drove or flew on one place, and where your kills and deaths were.
    /// A kill or death is placed at your nearest position sample on that map
    /// within 4 s of the kill-feed line.
    /// With `before`, only from battles before that one.
    pub fn heat(&self, key: &str, before: Option<i64>) -> Result<Option<Heat>> {
        let keys = self.place_keys(key)?;
        let Some(map) = self.maps_before(before)?.into_iter().find(|m| keys.contains(&m.key)) else { return Ok(None) };
        let asked: Option<String> = self.db.query_row("SELECT frame FROM maps WHERE key = ?1", [key], |r| r.get(0)).optional()?;
        let frame = asked.and_then(|f| serde_json::from_str::<MapFrame>(&f).ok()).unwrap_or_else(|| map.frame.clone());
        let before = before.unwrap_or(i64::MAX);
        let mut pts = vec![];
        let (mut kills, mut deaths) = (vec![], vec![]);
        for key in &keys {
            let mut q = self.db.prepare("SELECT x, y FROM samples WHERE map = ?1 AND match_id < ?2 AND x IS NOT NULL AND y IS NOT NULL")?;
            for p in q.query_map(params![key, before], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)))? {
                pts.push(p?);
            }
            let mut q = self.db.prepare(&format!(
                "SELECT match_id, t, {MY_KILL} FROM events WHERE ({MY_KILL} OR {MY_DEATH})
                   AND match_id < ?2 AND match_id IN (SELECT DISTINCT match_id FROM samples WHERE map = ?1)",
            ))?;
            let evs = q.query_map(params![key, before], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<Vec<(i64, f64, bool)>, _>>()?;
            for (id, t, kill) in evs {
                if let Some(p) = self.position(id, t, Some(key))? {
                    if kill { kills.push(p) } else { deaths.push(p) }
                }
            }
        }
        let (best, worst) = (top_squares(&frame, &kills), top_squares(&frame, &deaths));
        Ok(Some(Heat { map, cells: heat_cells(pts.into_iter()), n: crate::maps::HEAT_N, kills, deaths, best, worst }))
    }

    /// Where you were at second `t` of a battle, from the nearest sample within 4 s.
    pub(crate) fn position(&self, id: i64, t: f64, map: Option<&str>) -> Result<Option<[f64; 2]>> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT x, y FROM samples WHERE match_id = ?1 AND (?2 IS NULL OR map = ?2) AND x IS NOT NULL AND y IS NOT NULL
                   AND t > ?3 - 4 AND t < ?3 + 4 ORDER BY abs(t - ?3) LIMIT 1",
            )?
            .query_row(params![id, map, t], |r| Ok([r.get::<_, f64>(0)?, r.get::<_, f64>(1)?]))
            .optional()?)
    }

    /// Mark a battle won or lost, or take the mark away.
    pub fn set_result(&self, id: i64, result: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE matches SET result = ?2, result_from = 'you' WHERE id = ?1", params![id, result])?;
        Ok(())
    }

    /// Finished battles a replay could still tell something about.
    pub fn unread(&self) -> Result<Vec<crate::replays::Battle>> {
        let mut q = self.db.prepare(
            "SELECT id, CAST(strftime('%s', started_at) AS INTEGER), coalesce(duration_s, 0) FROM matches
             WHERE (lineup IS NULL OR result IS NULL AND result_from IS NULL) AND ended_at IS NOT NULL ORDER BY id",
        )?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What you took into a battle, as the game's replay says.
    pub fn set_replay_lineup(&self, id: i64, l: &crate::replays::Taken) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE matches SET lineup = ?2, real_br = ?3, real_top = ?4 WHERE id = ?1 AND lineup IS NULL",
            params![id, l.vehicles.join(","), l.br, l.top],
        )?;
        Ok(n > 0)
    }

    /// Your lineup's BR and the battle's highest, when a replay said so.
    pub fn real_brs(&self, id: i64) -> Result<Option<(f32, f32)>> {
        let brs = self.db.query_row("SELECT real_br, real_top FROM matches WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)));
        let (br, top): (Option<f32>, Option<f32>) = brs.optional()?.unwrap_or_default();
        Ok(br.zip(top))
    }

    /// Won or lost, as the game's replay says. What you marked stays.
    pub fn set_replay_result(&self, id: i64, won: bool) -> Result<bool> {
        let n = self.db.execute(
            "UPDATE matches SET result = ?2, result_from = 'replay' WHERE id = ?1 AND result IS NULL AND result_from IS NULL",
            params![id, if won { "won" } else { "lost" }],
        )?;
        Ok(n > 0)
    }

    /// The battle's number on the game's server and your team in it: its replay on this PC
    /// ends before the battle did.
    pub fn set_session(&self, id: i64, session: u64, team: i64) -> Result<()> {
        self.db.execute("UPDATE matches SET session = ?2, team = ?3 WHERE id = ?1", params![id, session as i64, team])?;
        Ok(())
    }

    /// The battles the game's server could still tell who won, newest first. One you
    /// started the app again in is on record twice, and here once.
    pub fn open_sessions(&self) -> Result<Vec<Session>> {
        let mut q = self.db.prepare(&format!(
            "SELECT session, team, min(CAST(strftime('%s', started_at) AS INTEGER)), total(duration_s) FROM matches
             WHERE {OPEN} GROUP BY session ORDER BY max(id) DESC",
        ))?;
        let rows = q.query_map([], |r| {
            Ok(Session { number: r.get::<_, i64>(0)? as u64, team: r.get(1)?, started: r.get(2)?, played_s: r.get(3)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What the game's server said of a battle: won, lost, or `None`, that it doesn't
    /// say. What you marked stays. How many battles on record that settled.
    pub fn set_server_result(&self, session: u64, won: Option<bool>) -> Result<usize> {
        let result = won.map(|w| if w { "won" } else { "lost" });
        let sql = match result {
            Some(_) => format!("UPDATE matches SET result = ?2, result_from = 'server' WHERE session = ?1 AND {OPEN}"),
            None => format!("UPDATE matches SET silent = 1, result = ?2 WHERE session = ?1 AND {OPEN}"),
        };
        Ok(self.db.execute(&sql, params![session as i64, result])?)
    }

    /// What `/mission.json` said last while the battle ran. Kept to find out whether
    /// it can be trusted to tell a win; nothing reads it yet.
    pub fn set_game_status(&self, id: i64, status: &str) -> Result<()> {
        self.db.execute("UPDATE matches SET game_status = ?2 WHERE id = ?1", params![id, status])?;
        Ok(())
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

    /// The saved frames of the maps one battle was on, by key.
    pub fn match_maps(&self, id: i64) -> Result<HashMap<String, MapFrame>> {
        let mut q = self.db.prepare("SELECT key, frame FROM maps WHERE key IN (SELECT DISTINCT map FROM samples WHERE match_id = ?1)")?;
        let rows = q.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().filter_map(|(k, f)| Some((k, serde_json::from_str(&f).ok()?))).collect())
    }

    /// What to call the map of every key.
    pub(crate) fn map_names(&self) -> Result<HashMap<String, String>> {
        let mut out = HashMap::new();
        for p in self.places()? {
            let name = p.iter().find_map(|m| m.my_name.clone()).or_else(|| p.iter().find_map(|m| m.name.clone()));
            let name = name.unwrap_or_else(|| format!("Map {}", p.iter().map(|m| m.number).min().unwrap_or(0)));
            out.extend(p.into_iter().map(|m| (m.key, name.clone())));
        }
        Ok(out)
    }

    pub fn matches(&self, limit: i64) -> Result<Vec<MatchRow>> {
        self.match_rows(limit, None)
    }

    fn match_rows(&self, limit: i64, only: Option<i64>) -> Result<Vec<MatchRow>> {
        // A battle in which the game gave no instruments still names your vehicles in
        // its kill feed.
        let mut q = self.db.prepare(&format!(
            r#"SELECT id, started_at, ended_at, duration_s, army, tier_label,
                 COALESCE((SELECT group_concat(vehicle_name, ', ') FROM match_vehicles v WHERE v.match_id = matches.id AND v.vehicle_id NOT LIKE 'dummy%'),
                   (SELECT group_concat(v, ', ') FROM (SELECT DISTINCT CASE WHEN by_me = 1 THEN actor_vehicle ELSE target_vehicle END v
                      FROM events e WHERE e.match_id = matches.id AND ({MY_KILL} OR {MY_DEATH}) ORDER BY t)), ''),
                 (SELECT count(*) FROM events e WHERE e.match_id = matches.id AND {MY_KILL}),
                 (SELECT count(*) FROM events e WHERE e.match_id = matches.id AND {MY_DEATH}),
                 result,
                 (SELECT count(*) FROM events e WHERE e.match_id = matches.id AND e.by_me = 1 AND e.action = 'achievement'),
                 map,
                 CASE WHEN result IS NULL THEN NULL ELSE coalesce(result_from, 'you') END, real_br, real_top, {OPEN}
               FROM matches WHERE ?2 IS NULL OR id = ?2 ORDER BY id DESC LIMIT ?1"#,
        ))?;
        let names = self.map_names()?;
        let rows = q.query_map(params![limit, only], |r| {
            let map: Option<String> = r.get(11)?;
            let real: (Option<f32>, Option<f32>) = (r.get(13)?, r.get(14)?);
            Ok(MatchRow {
                id: r.get(0)?,
                started_at: r.get(1)?,
                ended_at: r.get(2)?,
                duration_s: r.get(3)?,
                army: r.get(4)?,
                // What the replay says beats what the kill feed proved.
                tier_label: real.0.zip(real.1).map_or_else(|| r.get(5), |(br, top)| Ok(Some(crate::tier::known(br, top).label)))?,
                vehicles: r.get(6)?,
                kills: r.get(7)?,
                deaths: r.get(8)?,
                result: r.get(9)?,
                medals: r.get(10)?,
                map_name: map.as_ref().and_then(|k| names.get(k).cloned()),
                map,
                result_from: r.get(12)?,
                open: r.get(15)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn match_row(&self, id: i64) -> Result<Option<MatchRow>> {
        Ok(self.match_rows(1, Some(id))?.pop())
    }

    pub fn samples(&self, id: i64) -> Result<Vec<Sample>> {
        let mut q = self.db.prepare(
            "SELECT t, x, y, alt, tas, vy, ny, fuel, throttle, water, oil, energy, map FROM samples WHERE match_id = ?1 ORDER BY t",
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
                map: r.get(12)?,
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
            &format!("SELECT count(*) FROM events WHERE {DONE} AND {MY_KILL}"),
            [],
            |r| r.get(0),
        )?;
        let deaths: i64 = self.db.query_row(
            &format!("SELECT count(*) FROM events WHERE {DONE} AND {MY_DEATH}"),
            [],
            |r| r.get(0),
        )?;

        let mut q = self.db.prepare(&format!(
            r#"WITH k AS (SELECT actor_vehicle v, count(*) n FROM events WHERE {DONE} AND {MY_KILL} GROUP BY 1),
                    d AS (SELECT CASE WHEN on_me = 1 THEN target_vehicle ELSE actor_vehicle END v, count(*) n FROM events WHERE {DONE} AND {MY_DEATH} GROUP BY 1),
                    m AS (SELECT vehicle_name v, count(DISTINCT match_id) n FROM match_vehicles WHERE {DONE} GROUP BY 1),
                    names AS (SELECT v FROM k UNION SELECT v FROM d UNION SELECT v FROM m)
               SELECT names.v, COALESCE(m.n, 0), COALESCE(k.n, 0), COALESCE(d.n, 0)
               FROM names LEFT JOIN k ON k.v = names.v LEFT JOIN d ON d.v = names.v LEFT JOIN m ON m.v = names.v
               WHERE names.v IS NOT NULL"#,
        ))?;
        let rows = q
            .query_map([], |r| Ok(VehicleStat { vehicle: r.get(0)?, matches: r.get(1)?, kills: r.get(2)?, deaths: r.get(3)?, kd: 0.0 }))?
            .collect::<Result<Vec<_>, _>>()?;
        let per_vehicle = one_row_each(rows);

        let killers = |sql: &str| -> Result<Vec<Killer>> {
            let mut q = self.db.prepare(sql)?;
            let v = q
                .query_map([], |r| Ok(Killer { name: tidy(strip_tag(&r.get::<_, String>(0)?)), count: r.get(1)?, vehicle: r.get(2)? }))?
                .collect::<Result<Vec<_>, _>>()?;
            let mut out: Vec<Killer> = Vec::new();
            for k in v {
                match out.iter_mut().find(|o| o.name == k.name) {
                    Some(o) => o.count += k.count,
                    None => out.push(k),
                }
            }
            out.sort_by_key(|k| std::cmp::Reverse(k.count));
            out.truncate(15);
            Ok(out)
        };
        let top_killers = killers(&format!(
            r#"SELECT actor, count(*) c,
                 (SELECT e2.actor_vehicle FROM events e2 WHERE e2.actor = e.actor AND e2.on_me = 1 GROUP BY 1 ORDER BY count(*) DESC LIMIT 1)
               FROM events e WHERE on_me = 1 AND by_me = 0 AND {DONE} AND {MY_DEATH}
               GROUP BY actor ORDER BY c DESC"#,
        ))?;
        let top_killer_vehicles = killers(&format!(
            "SELECT actor_vehicle, count(*) c, NULL FROM events WHERE on_me = 1 AND by_me = 0 AND {DONE} AND {MY_DEATH} GROUP BY 1 ORDER BY c DESC",
        ))?;
        let victims_vehicles = killers(&format!(
            "SELECT target_vehicle, count(*) c, NULL FROM events WHERE {DONE} AND {MY_KILL} GROUP BY 1 ORDER BY c DESC",
        ))?;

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

/// One row per vehicle: the game writes some names with changing icons, and the feed
/// may shorten them.
fn one_row_each(rows: Vec<VehicleStat>) -> Vec<VehicleStat> {
    fn add(to: &mut VehicleStat, v: &VehicleStat) {
        to.matches += v.matches;
        to.kills += v.kills;
        to.deaths += v.deaths;
    }
    let mut out: Vec<VehicleStat> = Vec::new();
    for v in rows {
        let name = tidy(&v.vehicle);
        match out.iter_mut().find(|o| o.vehicle == name) {
            Some(o) => add(o, &v),
            None => out.push(VehicleStat { vehicle: name, ..v }),
        }
    }
    let (mut out, only_in_feed): (Vec<_>, Vec<_>) = out.into_iter().partition(|v| v.matches > 0);
    for v in only_in_feed {
        let mut full = out.iter_mut().filter(|o| short_for(&v.vehicle, &o.vehicle));
        match (full.next(), full.next()) {
            (Some(o), None) => add(o, &v),
            _ => out.push(v),
        }
    }
    for v in &mut out {
        v.kd = v.kills as f64 / v.deaths.max(1) as f64;
    }
    out.sort_by_key(|v| std::cmp::Reverse((v.matches, v.kills)));
    out
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::killfeed::parse;

    #[test]
    fn a_vehicle_with_two_spellings_is_one_row() {
        let r = Recorder::in_memory().unwrap();
        for name in ["F/A-18C", "\u{25c4}F/A-18C", "P-51D-20-NA", "M1128"] {
            let m = r.start_match(Some("air"), "Carlos").unwrap();
            r.add_vehicle(m, name, name, None).unwrap();
            r.end_match(m, 60.0, None).unwrap();
        }
        for (t, line) in ["Carlos (P-51D) shot down Hans (Yak-3)", "Carlos (\u{25c4}F/A-18C) shot down Hans (Yak-3)", "Carlos (M1) destroyed Hans (\u{25c4}Yak-3)"].iter().enumerate() {
            r.add_event(1, t as f64, &parse(line).unwrap(), line, true, false).unwrap();
        }
        let s = r.stats().unwrap();
        let rows: Vec<_> = s.per_vehicle.iter().map(|v| (v.vehicle.as_str(), v.matches, v.kills)).collect();
        assert_eq!(rows, [("F/A-18C", 2, 1), ("P-51D-20-NA", 1, 1), ("M1128", 1, 0), ("M1", 0, 1)]);
        assert_eq!((s.victims_vehicles[0].name.as_str(), s.victims_vehicles[0].count), ("Yak-3", 3));
    }

    #[test]
    fn a_replay_only_fills_what_you_left_open() {
        let r = Recorder::in_memory().unwrap();
        let m: Vec<i64> = (0..5).map(|_| r.start_match(Some("tank"), "Carlos").unwrap()).collect();
        for id in &m[..4] {
            r.end_match(*id, 300.0, None).unwrap();
        }
        r.set_result(m[1], Some("lost")).unwrap();
        // Marked and taken off again: you want it open.
        r.set_result(m[2], Some("won")).unwrap();
        r.set_result(m[2], None).unwrap();
        // The last one is still on. The others have no lineup yet; without a result only two.
        let unread = || r.unread().unwrap().iter().map(|b| b.0).collect::<Vec<_>>();
        assert_eq!(unread(), m[..4]);
        assert_eq!(r.unread().unwrap()[0].2, 300.0);
        let took = crate::replays::Taken { vehicles: vec!["us_xm1_gm".into(), "a_10a_early".into()], br: 9.7, top: 10.0 };
        assert_eq!([0, 1, 2, 3, 3].map(|i| r.set_replay_lineup(m[i], &took).unwrap()), [true, true, true, true, false]);
        assert_eq!(unread(), [m[0], m[3]]);
        assert_eq!((r.real_brs(m[0]).unwrap(), r.real_brs(m[4]).unwrap(), r.real_brs(99).unwrap()), (Some((9.7, 10.0)), None, None));
        assert_eq!(m.iter().map(|id| r.set_replay_result(*id, true).unwrap()).collect::<Vec<_>>()[..4], [true, false, false, true]);
        let said = |id: i64| r.match_row(id).unwrap().map(|x| (x.result, x.result_from)).unwrap();
        let (won, lost, you, replay) = (Some("won".to_string()), Some("lost".to_string()), Some("you".to_string()), Some("replay".to_string()));
        assert_eq!(said(m[0]), (won.clone(), replay));
        assert_eq!(said(m[1]), (lost.clone(), you.clone()));
        assert_eq!(said(m[2]), (None, None));
        // Yours wins over the replay's.
        r.set_result(m[0], Some("lost")).unwrap();
        assert_eq!(said(m[0]), (lost, you.clone()));
        // Marked by a version that didn't say who by: it was you.
        r.db.execute("UPDATE matches SET result = 'won', result_from = NULL WHERE id = ?1", [m[2]]).unwrap();
        assert_eq!(said(m[2]), (won, you));
        // With the real BRs the verdict and the figures by BR are facts, whatever was seen.
        r.save_brs(m[0], None, Some(10.3)).unwrap();
        assert_eq!(r.match_row(m[0]).unwrap().unwrap().tier_label.as_deref(), Some("Uptier: +0.3 (match top 10.0)"));
        let s = &r.by_br().unwrap()[0];
        assert_eq!((s.br, s.battles, s.uptiered, s.full), (9.7, 4, 4, 0));
    }

    #[test]
    fn the_server_only_fills_what_is_still_open() {
        let r = Recorder::in_memory().unwrap();
        let m: Vec<i64> = (0..6).map(|_| r.start_match(Some("tank"), "Carlos").unwrap()).collect();
        for id in &m[..5] {
            r.end_match(*id, 300.0, None).unwrap();
        }
        // The first two are the same battle. The last one is still on.
        for (id, n) in m.iter().zip([u64::MAX - 7, u64::MAX - 7, 2, 3, 4, 5]) {
            r.set_session(*id, n, 2).unwrap();
        }
        let open = || r.open_sessions().unwrap().iter().map(|s| s.number).collect::<Vec<_>>();
        assert_eq!(open(), [4, 3, 2, u64::MAX - 7]);
        assert_eq!((r.open_sessions().unwrap()[3].played_s, r.open_sessions().unwrap()[0].team), (600.0, 2));
        r.set_result(m[2], Some("lost")).unwrap();
        // Marked and taken off again: you want it without a result.
        r.set_result(m[3], Some("won")).unwrap();
        r.set_result(m[3], None).unwrap();
        assert_eq!(open(), [4, u64::MAX - 7]);
        assert_eq!([u64::MAX - 7, 2, 3].map(|n| r.set_server_result(n, Some(true)).unwrap()), [2, 0, 0]);
        let row = |id: i64| r.match_row(id).unwrap().unwrap();
        assert_eq!((row(m[1]).result.as_deref(), row(m[1]).result_from.as_deref(), row(m[1]).open), (Some("won"), Some("server"), false));
        assert_eq!((row(m[2]).result.as_deref(), row(m[3]).result), (Some("lost"), None));
        // It doesn't say: not asked again, and still yours to mark.
        assert!(row(m[4]).open);
        assert_eq!([r.set_server_result(4, None).unwrap(), r.set_server_result(4, Some(true)).unwrap()], [1, 0]);
        assert_eq!((row(m[4]).open, row(m[4]).result, open()), (false, None, vec![]));
        r.set_result(m[4], Some("won")).unwrap();
        assert_eq!(row(m[4]).result_from.as_deref(), Some("you"));
    }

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
        // The battle you are in counts once it is over; the spawn screen's stand-in
        // aircraft is no vehicle of yours.
        let live = r.start_match(Some("air"), "Carlos").unwrap();
        r.add_vehicle(live, "dummy_plane", "dummy_plane", None).unwrap();
        r.add_event(live, 5.0, &k, "x", true, false).unwrap();
        assert_eq!((r.stats().unwrap().kills, r.stats().unwrap().matches), (1, 1));
        // Named by the feed, as long as the game's instruments don't say more.
        assert_eq!(r.match_row(live).unwrap().unwrap().vehicles, "P-51D-5");
        r.end_match(live, 60.0, None).unwrap();
        assert_eq!((r.stats().unwrap().kills, r.stats().unwrap().matches), (2, 2));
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
        let at = |br, played, battles, uptiered, full| BrStat {
            army: "tank".into(), br, played, kills: 0, deaths: 0, won: 0, lost: 0, battles, uptiered, full,
        };
        assert_eq!(r.by_br().unwrap(), [at(9.7, 7, 5, 4, 2), at(10.3, 1, 1, 0, 0)]);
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
        let l = r.past_lineup("tank", &["tankModels/leo1"]).unwrap().unwrap();
        assert_eq!((l.vehicles, l.maybe, l.br), (vec!["leo1".to_string(), "tam".into()], vec!["old_a".to_string()], None));
        assert_eq!(r.past_lineup("tank", &["unknown"]).unwrap(), None);
        assert_eq!(r.past_lineup("air", &["leo1"]).unwrap(), None);
    }

    #[test]
    fn heat_places_kills_and_deaths_on_their_map_only() {
        let r = Recorder::in_memory().unwrap();
        let frame = MapFrame { map_min: [0.0, 0.0], map_max: [2048.0, 2048.0], grid_zero: Some([124.0, 1924.0]), grid_steps: Some([250.0, 250.0]), grid_size: Some([1800.0, 1800.0]) };
        r.save_map("00000000000000aa", &frame, None).unwrap();
        r.save_map("00000000000000aa", &frame, Some("Hollow Ford")).unwrap();
        r.save_map("00000000000000aa", &frame, None).unwrap(); // keeps the name
        let m = r.start_match(Some("tank"), "Carlos").unwrap();
        let at = |t: f64, x: f64, y: f64, map: &str| Sample { t, x: Some(x), y: Some(y), map: Some(map.into()), ..Default::default() };
        r.add_sample(m, &at(9.5, 0.25, 0.75, "00000000000000aa")).unwrap();
        r.add_sample(m, &at(19.0, 0.5, 0.5, "00000000000000aa")).unwrap();
        // Later in a plane, on the air map: not part of this map's heat.
        r.add_sample(m, &at(60.0, 0.9, 0.1, "00000000000000bb")).unwrap();
        r.add_event(m, 10.0, &parse("Carlos (Pz.IV H) destroyed Hans (M4A1)").unwrap(), "k", true, false).unwrap();
        r.add_event(m, 20.0, &parse("Ivan (T-34) destroyed Carlos (Pz.IV H)").unwrap(), "d", false, true).unwrap();
        r.add_event(m, 61.0, &parse("Carlos (P-51D-5) shot down Ivan (Yak-3)").unwrap(), "k2", true, false).unwrap();
        let maps = r.maps().unwrap();
        assert_eq!(maps.len(), 1, "the air map has no saved frame, so it is not listed");
        assert_eq!(maps[0].name.as_deref(), Some("Hollow Ford"));
        assert_eq!(maps[0].battles, 1);
        let h = r.heat("00000000000000aa", None).unwrap().unwrap();
        assert_eq!(h.cells.iter().sum::<u32>(), 2);
        assert_eq!(h.kills, vec![[0.25, 0.75]]);
        assert_eq!(h.deaths, vec![[0.5, 0.5]]);
        assert!(r.heat("00000000000000cc", None).unwrap().is_none());
        // While this battle runs, it is not yet part of the past.
        assert!(r.heat("00000000000000aa", Some(m)).unwrap().is_none());
    }

    #[test]
    fn counts_players_only_and_crashes_as_deaths() {
        let r = Recorder::in_memory().unwrap();
        let m = r.start_match(Some("tank"), "Carlos").unwrap();
        for (i, (l, by_me, on_me)) in [
            ("Carlos (P-47D) destroyed Ivan (T-34)", true, false),
            ("Carlos (P-47D) destroyed [ai] Recon Micro", true, false),
            ("Carlos (P-47D) has crashed.", true, false),
            ("Ivan (T-34) destroyed Carlos (Pz.IV H)", false, true),
        ].into_iter().enumerate() {
            r.add_event(m, i as f64, &parse(l).unwrap(), l, by_me, on_me).unwrap();
        }
        r.end_match(m, 60.0, None).unwrap();
        let row = r.match_row(m).unwrap().unwrap();
        assert_eq!((row.kills, row.deaths), (1, 2));
        let s = r.stats().unwrap();
        assert_eq!((s.kills, s.deaths), (1, 2));
        let of = |v: &str| s.per_vehicle.iter().find(|x| x.vehicle == v).map(|x| (x.kills, x.deaths));
        assert_eq!((of("P-47D"), of("Pz.IV H")), (Some((1, 1)), Some((0, 1))));
    }

    #[test]
    fn a_map_in_two_modes_is_one_place() {
        let r = Recorder::in_memory().unwrap();
        let frame = |grid: f64| MapFrame { map_min: [0.0; 2], map_max: [4096.0; 2], grid_zero: Some([0.0, 4096.0]), grid_steps: Some([grid / 8.0; 2]), grid_size: Some([grid; 2]) };
        let battle = |key: &str, result: Option<&str>| {
            let m = r.start_match(Some("tank"), "Carlos").unwrap();
            r.add_sample(m, &Sample { t: 1.0, x: Some(0.1), y: Some(0.1), map: Some(key.into()), ..Default::default() }).unwrap();
            r.end_match(m, 60.0, None).unwrap();
            r.set_result(m, result).unwrap();
            m
        };
        let (dom, conquest, other) = ("00000000000000a1", "00000000000000a2", "00000000000000b1");
        r.save_map(dom, &frame(1400.0), Some("Mozdok")).unwrap();
        r.save_map(conquest, &frame(2300.0), None).unwrap();
        r.save_map(other, &frame(1400.0), None).unwrap();
        for (k, pic) in [(dom, "p1"), (conquest, "p1"), (other, "p2")] {
            r.set_picture(k, Some(pic)).unwrap();
        }
        battle(dom, Some("won"));
        let second = battle(conquest, Some("lost"));
        battle(other, None);
        let maps = r.maps().unwrap();
        assert_eq!(maps.iter().map(|m| (m.name.as_deref(), m.battles, m.won, m.lost)).collect::<Vec<_>>(), [(None, 1, 0, 0), (Some("Mozdok"), 2, 1, 1)]);
        assert_eq!(r.heat(conquest, None).unwrap().unwrap().cells.iter().sum::<u32>(), 2);
        assert_eq!(r.match_row(second).unwrap().unwrap().map_name.as_deref(), Some("Mozdok"));
        // Your own name and note belong to the place, and your name wins.
        r.describe_map(conquest, Some(" My town "), Some("hold the hill")).unwrap();
        let m = r.maps().unwrap().into_iter().find(|m| m.battles == 2).unwrap();
        assert_eq!((m.name.as_deref(), m.named_by_you, m.note.as_str()), (Some("My town"), true, "hold the hill"));
        r.describe_map(dom, Some(""), None).unwrap();
        let m = r.maps().unwrap().into_iter().find(|m| m.battles == 2).unwrap();
        assert_eq!((m.name.as_deref(), m.named_by_you, m.note.as_str()), (Some("Mozdok"), false, "hold the hill"));
        // A plane's air map doesn't become the battle's map.
        let m = r.start_match(Some("tank"), "Carlos").unwrap();
        for (t, key, alt) in [(1.0, dom, None), (2.0, "00000000000000d1", Some(900.0)), (3.0, "00000000000000d1", Some(950.0))] {
            r.add_sample(m, &Sample { t, x: Some(0.1), y: Some(0.1), alt, map: Some(key.into()), ..Default::default() }).unwrap();
        }
        r.end_match(m, 60.0, None).unwrap();
        assert_eq!(r.match_row(m).unwrap().unwrap().map.as_deref(), Some(dom));
        r.delete_match(m).unwrap();
        // Giving an unnamed map a known name joins the two.
        r.found_name(dom, "Something else").unwrap();
        r.found_name(other, "Mozdok").unwrap();
        assert_eq!(r.maps().unwrap().iter().map(|m| m.battles).collect::<Vec<_>>(), [3]);
        // The same picture on a map of another size is a mistake, not a place.
        let air = MapFrame { map_max: [65536.0; 2], ..frame(65536.0) };
        r.save_map("00000000000000c1", &air, None).unwrap();
        r.set_picture("00000000000000c1", Some("p1")).unwrap();
        assert!(r.picture_is_doubtful(dom).unwrap() && r.picture_is_doubtful("00000000000000c1").unwrap());
        assert!(!r.picture_is_doubtful(other).unwrap());
    }
}

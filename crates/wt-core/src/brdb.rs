//! Vehicle → battle rating database.
//!
//! Built from the community datamine (github.com/gszabi99/War-Thunder-Datamine):
//! `char.vromfs.bin_u/config/wpcost.blkx` holds each vehicle's economic rank per
//! mode (BR = rank / 3 + 1.0), another one for aircraft in ground battles, how much
//! guided weapons add there, and `lang.vromfs.bin_u/lang/units.csv` holds the
//! English names the kill feed shows. A snapshot ships inside the binary and can be
//! refreshed at runtime after a game patch.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DATAMINE_RAW: &str =
    "https://raw.githubusercontent.com/gszabi99/War-Thunder-Datamine/master";
pub const WPCOST_PATH: &str = "char.vromfs.bin_u/config/wpcost.blkx";
pub const UNITS_CSV_PATH: &str = "lang.vromfs.bin_u/lang/units.csv";

static BUNDLED: &str = include_str!("../data/vehicles.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GameMode {
    Arcade,
    #[default]
    Realistic,
    Simulator,
}

impl GameMode {
    fn idx(self) -> usize {
        match self {
            GameMode::Arcade => 0,
            GameMode::Realistic => 1,
            GameMode::Simulator => 2,
        }
    }
}

/// Which battle domain a vehicle belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Domain {
    Ground,
    Air,
    Heli,
    Naval,
}

impl Domain {
    /// The domain a vehicle class belongs to (`unitClass` in the game files).
    /// The class is authoritative: the move type is missing for many vehicles,
    /// and guessing from words in it once put every heavy tank in the air and
    /// "tank_destroyer" at sea.
    pub fn from_class(class: &str) -> Option<Domain> {
        match class {
            "exp_helicopter" => Some(Domain::Heli),
            "exp_tank" | "exp_light_tank" | "exp_medium_tank" | "exp_heavy_tank" | "exp_tank_destroyer"
            | "exp_SPAA" => Some(Domain::Ground),
            "exp_fighter" | "exp_bomber" | "exp_assault" => Some(Domain::Air),
            c if c.contains("boat")
                || c.contains("ship")
                || c.contains("cruiser")
                || c.contains("chaser")
                || c.contains("barge")
                || c == "exp_destroyer" =>
            {
                Some(Domain::Naval)
            }
            _ => None,
        }
    }

    /// Map the `army` field from `/indicators`.
    pub fn from_army(army: &str) -> Option<Domain> {
        match army {
            "tank" => Some(Domain::Ground),
            "air" => Some(Domain::Air),
            "ship" => Some(Domain::Naval),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vehicle {
    pub id: String,
    /// Shop and full names. The first is the shop name.
    pub names: Vec<String>,
    /// Short names (`_1` in units.csv), e.g. "F4U-4" for the F4U-4B.
    #[serde(default)]
    pub short_names: Vec<String>,
    /// Very short / family names (e.g. "P-51", "Medium tank"). Only used when no
    /// primary name matches, and dropped when they're too generic.
    #[serde(default)]
    pub alt_names: Vec<String>,
    /// Battle rating for [arcade, realistic, simulator].
    pub br: [f32; 3],
    /// An aircraft's own rating in ground battles [realistic, simulator], where the
    /// game has one: the A-10A Early is 9.0 against aircraft and 9.7 over tanks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tank_br: Option<[f32; 2]>,
    /// What its guided weapons can add in a ground battle, in steps of a third of a
    /// BR, lowest first. The A-10A Early is 11.0 there with Mavericks: 4 steps.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guided: Vec<u8>,
    pub class: String,
    pub domain: Domain,
    pub country: String,
}

impl Vehicle {
    pub fn br(&self, mode: GameMode) -> f32 {
        self.br[mode.idx()]
    }
    /// Its BR in a battle of this kind, without guided weapons.
    pub fn br_in(&self, mode: GameMode, battle: Option<Domain>) -> f32 {
        match (self.tank_br, mode, battle) {
            (Some(t), GameMode::Realistic, Some(Domain::Ground)) => t[0],
            (Some(t), GameMode::Simulator, Some(Domain::Ground)) => t[1],
            _ => self.br(mode),
        }
    }
    /// The BRs its guided weapons can give it in a ground battle, lowest first.
    pub fn guided_brs(&self, mode: GameMode) -> Vec<f32> {
        let rank = ((self.br_in(mode, Some(Domain::Ground)) - 1.0) * 3.0).round();
        self.guided.iter().map(|&add| econ_to_br(f64::from(rank) + f64::from(add))).collect()
    }
    /// The name to show: the localised name without WT's icon glyphs
    /// ("▃Bf 109 F-4" for the captured US copy reads "Bf 109 F-4").
    pub fn display_name(&self) -> String {
        clean_name(self.names.first().map(String::as_str).unwrap_or(&self.id), false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrDbFile {
    pub generated: String,
    pub vehicles: Vec<Vehicle>,
}

#[derive(Debug, Clone)]
pub struct BrDb {
    pub generated: String,
    vehicles: Vec<Vehicle>,
    by_id: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    by_short: HashMap<String, Vec<usize>>,
    by_alt: HashMap<String, Vec<usize>>,
}

/// A name shared by vehicles more than this far apart (realistic BR) tells us
/// nothing useful, e.g. "Medium tank" or "Bf 109".
const MAX_NAME_SPREAD: f32 = 1.0;

/// Normalise a display name so that kill-feed text matches the localisation file:
/// lower-case, drop WT's private-use icon glyphs, unify spaces.
pub fn normalize_name(s: &str) -> String {
    clean_name(s, true)
}

/// Drop WT's private-use icon glyphs and unify spaces; lower-case when `lower`.
fn clean_name(s: &str, lower: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for ch in s.chars() {
        let c = if ch == '\u{a0}' || ch == '\u{200b}' { ' ' } else { ch };
        let keep = c.is_alphanumeric() || " .-/()'+,&:№#".contains(c);
        if !keep {
            continue;
        }
        if c == ' ' {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            if lower {
                out.extend(c.to_lowercase());
            } else {
                out.push(c);
            }
            last_space = false;
        }
    }
    out.trim().to_string()
}

/// `rank`: the game's "economic rank".
pub(crate) fn econ_to_br(rank: f64) -> f32 {
    ((rank / 3.0 + 1.0) * 10.0).round() as f32 / 10.0
}

impl BrDb {
    pub fn bundled() -> Self {
        let file: BrDbFile = serde_json::from_str(BUNDLED).expect("bundled vehicles.json");
        Self::from_file(file)
    }

    pub fn from_file(file: BrDbFile) -> Self {
        let mut by_id = HashMap::new();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_short: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_alt: HashMap<String, Vec<usize>> = HashMap::new();
        let index = |map: &mut HashMap<String, Vec<usize>>, n: &str, i: usize| {
            let k = normalize_name(n);
            if k.is_empty() {
                return;
            }
            let e = map.entry(k).or_default();
            if !e.contains(&i) {
                e.push(i);
            }
        };
        // Files generated before the class-based fix carry wrong domains; the
        // class always wins.
        let mut file = file;
        for v in &mut file.vehicles {
            if let Some(d) = Domain::from_class(&v.class) {
                v.domain = d;
            }
        }
        for (i, v) in file.vehicles.iter().enumerate() {
            by_id.insert(v.id.to_lowercase(), i);
            for n in &v.names {
                index(&mut by_name, n, i);
            }
            for n in &v.short_names {
                index(&mut by_short, n, i);
            }
            for n in &v.alt_names {
                index(&mut by_alt, n, i);
            }
        }
        let vehicles = file.vehicles;
        let too_generic = |ids: &Vec<usize>| {
            let brs = ids.iter().map(|&i| vehicles[i].br[1]);
            let (lo, hi) = brs.fold((f32::MAX, f32::MIN), |(l, h), b| (l.min(b), h.max(b)));
            hi - lo > MAX_NAME_SPREAD
        };
        // Exact names win; a short name only applies when no vehicle is called
        // that; class/family names only when they're specific enough.
        by_short.retain(|k, ids| !by_name.contains_key(k) && !too_generic(ids));
        by_alt.retain(|k, ids| !by_name.contains_key(k) && !by_short.contains_key(k) && !too_generic(ids));
        Self { generated: file.generated, vehicles, by_id, by_name, by_short, by_alt }
    }

    pub fn len(&self) -> usize {
        self.vehicles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vehicles.is_empty()
    }

    /// Look up by the internal id from `/indicators` `type`, e.g.
    /// `tankModels/germ_pzkpfw_IV_ausf_H` or `p-51d-5`.
    pub fn by_id(&self, raw: &str) -> Option<&Vehicle> {
        let id = raw.rsplit('/').next().unwrap_or(raw).to_lowercase();
        self.by_id.get(&id).map(|&i| &self.vehicles[i])
    }

    /// All vehicles whose display name matches the kill-feed name.
    pub fn by_name(&self, name: &str) -> Vec<&Vehicle> {
        let k = normalize_name(name);
        self.by_name
            .get(&k)
            .or_else(|| self.by_short.get(&k))
            .or_else(|| self.by_alt.get(&k))
            .map(|v| v.iter().map(|&i| &self.vehicles[i]).collect())
            .unwrap_or_default()
    }

    /// Resolve a kill-feed name to a single BR for a domain. When several vehicles
    /// share the name we return the lowest BR, which keeps uptier detection
    /// conservative (we never claim an uptier we can't prove).
    pub fn resolve(&self, name: &str, mode: GameMode, domain: Option<Domain>) -> Option<Resolved> {
        let all = self.by_name(name);
        let filtered: Vec<&Vehicle> = match domain {
            Some(d) => {
                let f: Vec<_> = all.iter().copied().filter(|v| v.domain == d).collect();
                if f.is_empty() { all.clone() } else { f }
            }
            None => all.clone(),
        };
        let first = filtered.first()?;
        let min = filtered.iter().map(|v| v.br_in(mode, domain)).fold(f32::MAX, f32::min);
        let max = filtered.iter().map(|v| v.br_in(mode, domain)).fold(f32::MIN, f32::max);
        Some(Resolved {
            id: first.id.clone(),
            name: first.display_name().to_string(),
            br: min,
            br_max: max,
            domain: first.domain,
            ambiguous: filtered.len() > 1 && (max - min).abs() > 0.01,
        })
    }

    /// Build from raw datamine files.
    pub fn from_datamine(wpcost_json: &str, units_csv: &str, generated: String) -> Result<BrDbFile> {
        let wp: HashMap<String, Value> =
            serde_json::from_str(wpcost_json).context("parsing wpcost.blkx")?;

        // id -> [shop, _0, _1, _2] English names
        let mut names: HashMap<String, [Option<String>; 4]> = HashMap::new();
        let mut rdr = csv::ReaderBuilder::new()
            .delimiter(b';')
            .flexible(true)
            .has_headers(true)
            .from_reader(units_csv.as_bytes());
        for rec in rdr.records() {
            let Ok(rec) = rec else { continue };
            let (Some(key), Some(en)) = (rec.get(0), rec.get(1)) else { continue };
            let key = key.trim_start_matches("ships/");
            let (id, slot) = if let Some(id) = key.strip_suffix("_shop") {
                (id, 0)
            } else if let Some(id) = key.strip_suffix("_0") {
                (id, 1)
            } else if let Some(id) = key.strip_suffix("_1") {
                (id, 2)
            } else if let Some(id) = key.strip_suffix("_2") {
                (id, 3)
            } else {
                continue;
            };
            if !wp.contains_key(id) || en.trim().is_empty() {
                continue;
            }
            names.entry(id.to_string()).or_default()[slot] = Some(en.trim().to_string());
        }

        let mut vehicles = Vec::new();
        for (id, v) in &wp {
            let Some(o) = v.as_object() else { continue };
            let r = |k: &str| o.get(k).and_then(Value::as_f64);
            let (Some(a), Some(h), Some(s)) = (
                r("economicRankArcade"),
                r("economicRankHistorical"),
                r("economicRankSimulation"),
            ) else {
                continue;
            };
            let tank_br = r("economicRankTankHistorical").zip(r("economicRankTankSimulation")).map(|(h, s)| [econ_to_br(h), econ_to_br(s)]);
            let mods = o.get("modifications").and_then(Value::as_object);
            let mut guided: Vec<u8> = mods.into_iter().flat_map(|m| m.values()).filter_map(|m| m.get("addMrank")?.as_u64()?.try_into().ok()).collect();
            guided.sort_unstable();
            guided.dedup();
            let class = o.get("unitClass").and_then(Value::as_str).unwrap_or("").to_string();
            let mv = o.get("unitMoveType").and_then(Value::as_str).unwrap_or("");
            let domain = Domain::from_class(&class).unwrap_or(match mv {
                "tank" => Domain::Ground,
                "ship" => Domain::Naval,
                _ => Domain::Air,
            });
            let country = o
                .get("country")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim_start_matches("country_")
                .to_string();
            let mut nm: Vec<String> = Vec::new();
            let mut short: Vec<String> = Vec::new();
            let mut alt: Vec<String> = Vec::new();
            if let Some(n) = names.get(id) {
                for x in n[..2].iter().flatten() {
                    if !nm.contains(x) {
                        nm.push(x.clone());
                    }
                }
                if let Some(x) = &n[2] {
                    if !nm.contains(x) {
                        short.push(x.clone());
                    }
                }
                if let Some(x) = &n[3] {
                    if !nm.contains(x) && !short.contains(x) {
                        alt.push(x.clone());
                    }
                }
            }
            vehicles.push(Vehicle {
                id: id.clone(),
                names: nm,
                short_names: short,
                alt_names: alt,
                br: [econ_to_br(a), econ_to_br(h), econ_to_br(s)],
                tank_br,
                guided,
                class,
                domain,
                country,
            });
        }
        vehicles.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(BrDbFile { generated, vehicles })
    }

    /// Download fresh datamine files and rebuild.
    pub async fn download() -> Result<BrDbFile> {
        let http = reqwest::Client::new();
        let wp = http
            .get(format!("{DATAMINE_RAW}/{WPCOST_PATH}"))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let units = http
            .get(format!("{DATAMINE_RAW}/{UNITS_CSV_PATH}"))
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        Self::from_datamine(&wp, &units, chrono::Utc::now().format("%Y-%m-%d").to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Resolved {
    pub id: String,
    pub name: String,
    pub br: f32,
    pub br_max: f32,
    pub domain: Domain,
    pub ambiguous: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn econ_rank_conversion() {
        assert_eq!(econ_to_br(9.0), 4.0);
        assert_eq!(econ_to_br(10.0), 4.3);
        assert_eq!(econ_to_br(11.0), 4.7);
        assert_eq!(econ_to_br(0.0), 1.0);
    }

    #[test]
    fn normalizes_glyphs() {
        assert_eq!(normalize_name("▄Tiger II (H)\u{a0}"), "tiger ii (h)");
        assert_eq!(normalize_name("  Pz.IV   H "), "pz.iv h");
        assert_eq!(clean_name("▃Bf 109 F-4", false), "Bf 109 F-4");
    }

    #[test]
    fn bundled_db_has_known_vehicles() {
        let db = BrDb::bundled();
        assert!(db.len() > 1000, "only {} vehicles", db.len());
        let p = db.by_id("tankModels/germ_pzkpfw_IV_ausf_H").expect("pz iv h");
        assert_eq!(p.domain, Domain::Ground);
        let r = db.resolve("Pz.IV H", GameMode::Realistic, Some(Domain::Ground)).unwrap();
        assert!(r.br >= 1.0);
        assert!(db.by_id("p-51d-5").is_some());
        // Generic class names must not resolve.
        assert!(db.resolve("Medium tank", GameMode::Realistic, Some(Domain::Ground)).is_none());
        let t = db.resolve("Tiger II", GameMode::Realistic, Some(Domain::Ground)).unwrap();
        assert!(t.br >= 6.0, "{t:?}");
        let f = db.resolve("F4U-4", GameMode::Realistic, Some(Domain::Air)).unwrap();
        assert!((f.br - 4.3).abs() < 0.01, "{f:?}");
        let y = db.resolve("Yak-3", GameMode::Realistic, Some(Domain::Air)).unwrap();
        assert!((y.br - 4.7).abs() < 0.01);
    }

    #[test]
    fn aircraft_have_another_br_over_tanks() {
        // Checked against 2675 lineups in the game's replays (2026-12-25).
        let db = BrDb::bundled();
        let a10 = db.by_id("a_10a_early").unwrap();
        let (rb, ground) = (GameMode::Realistic, Some(Domain::Ground));
        assert_eq!((a10.br_in(rb, Some(Domain::Air)), a10.br_in(rb, ground)), (9.0, 9.7));
        assert_eq!(a10.br_in(GameMode::Arcade, ground), a10.br(GameMode::Arcade));
        assert_eq!(a10.guided_brs(rb), [11.0]);
        let mig = db.by_id("mig_23ml").unwrap();
        assert_eq!((mig.br_in(rb, None), mig.br_in(rb, ground)), (11.7, 10.7));
        let tank = db.by_id("us_xm1_gm").unwrap();
        assert_eq!((tank.br_in(rb, ground), tank.guided_brs(rb)), (9.7, vec![]));
        // The kill feed's names too, in the kind of battle they are in.
        assert_eq!(db.resolve("A-10A", rb, ground).unwrap().br, 9.7);
    }

    #[test]
    fn every_ground_class_is_ground() {
        // Seen in a real battle: the CT-CV 105HP (10.0) proved a bigger uptier
        // than the verdict said, because it was filed as an aircraft.
        let db = BrDb::bundled();
        let r = db.resolve("CT-CV 105HP", GameMode::Realistic, Some(Domain::Ground)).unwrap();
        assert_eq!(r.domain, Domain::Ground);
        assert!((r.br - 10.0).abs() < 0.01);
        for v in &db.vehicles {
            let want = match v.class.as_str() {
                "exp_tank" | "exp_heavy_tank" | "exp_tank_destroyer" | "exp_SPAA" => Some(Domain::Ground),
                "exp_submarine_chaser" | "exp_naval_ferry_barge" | "exp_destroyer" => Some(Domain::Naval),
                _ => None,
            };
            if let Some(w) = want {
                assert_eq!(v.domain, w, "{} ({})", v.display_name(), v.class);
            }
        }
    }
}

//! Your battles by nation: every lineup you took and every vehicle you drove, with
//! what you did in each.

use crate::brdb::{normalize_name, BrDb, Domain, GameMode};
use crate::killfeed::{short_for, tidy};
use serde::Serialize;

/// One finished battle, as [`crate::recorder::Recorder::outings`] reads it.
#[derive(Debug, Clone, Default)]
pub struct Outing {
    pub army: Option<String>,
    /// Vehicle ids from the replay.
    pub lineup: Option<Vec<String>>,
    /// The lineup's BR, from the replay too.
    pub br: Option<f64>,
    pub won: Option<bool>,
    /// Id and name of what you spawned.
    pub spawned: Vec<(String, String)>,
    /// The vehicle you were in for each kill (true) and each death (false).
    pub marks: Vec<(String, bool)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Score {
    pub battles: u32,
    pub kills: u32,
    pub deaths: u32,
    pub won: u32,
    pub lost: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Driven {
    /// Lower case, as the wiki names its pictures.
    pub id: String,
    pub name: String,
    pub br: Option<f32>,
    /// `battles` are the ones you drove it in.
    #[serde(flatten)]
    pub score: Score,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lineup {
    /// "tank", "air" or "ship".
    pub army: String,
    pub br: Option<f32>,
    /// False: no replay told it, so it is only what you spawned.
    pub known: bool,
    pub vehicles: Vec<Driven>,
    /// What you drove that wasn't in the lineup.
    pub others: Vec<Driven>,
    #[serde(flatten)]
    pub score: Score,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Nation {
    /// As in the vehicle list: "usa", "germany", "ussr"…
    pub country: String,
    pub lineups: Vec<Lineup>,
    pub vehicles: Vec<Driven>,
    #[serde(flatten)]
    pub score: Score,
}

impl Score {
    fn add(&mut self, o: &Score) {
        self.battles += o.battles;
        self.kills += o.kills;
        self.deaths += o.deaths;
        self.won += o.won;
        self.lost += o.lost;
    }
}

/// Test flights leave these behind.
fn real(id: &str) -> bool {
    !id.starts_with("dummy")
}

fn lower_id(raw: &str) -> String {
    raw.rsplit('/').next().unwrap_or(raw).to_lowercase()
}

/// Which of these vehicles the kill feed means: it shortens some names.
fn meant<'a>(name: &str, among: &'a [Driven], db: &BrDb) -> Option<&'a str> {
    let (shown, plain) = (tidy(name), normalize_name(name));
    let called = |id: &str, all: bool| {
        db.by_id(id).is_some_and(|v| {
            let more = v.short_names.iter().chain(&v.alt_names).filter(|_| all);
            v.names.iter().chain(more).any(|n| normalize_name(n) == plain)
        })
    };
    let one = |is: &dyn Fn(&Driven) -> bool| among.iter().find(|d| is(d)).map(|d| d.id.as_str());
    one(&|d| d.name == shown)
        .or_else(|| one(&|d| called(&d.id, false)))
        .or_else(|| one(&|d| called(&d.id, true)))
        .or_else(|| one(&|d| short_for(&shown, &d.name)))
}

fn add_to(list: &mut Vec<Driven>, d: &Driven) {
    match list.iter_mut().find(|x| x.id == d.id) {
        Some(x) => {
            x.br = d.br;
            x.score.add(&d.score);
        }
        None => list.push(d.clone()),
    }
}

/// `battles` oldest first. Nations, lineups and vehicles come with the most played first.
pub fn nations(battles: &[Outing], db: &BrDb, mode: GameMode) -> Vec<Nation> {
    let mut out: Vec<Nation> = vec![];
    for b in battles {
        let spawned: Vec<(String, &str)> = b.spawned.iter().map(|(id, name)| (lower_id(id), name.as_str())).filter(|(id, _)| real(id)).collect();
        let mut took: Vec<String> = match &b.lineup {
            Some(l) => l.iter().map(|v| lower_id(v)).collect(),
            None => spawned.iter().map(|s| s.0.clone()).collect(),
        };
        took.sort();
        took.dedup();
        let domains: Vec<Domain> = took.iter().filter_map(|id| db.by_id(id)).map(|v| v.domain).collect();
        let Some(country) = took.iter().find_map(|id| db.by_id(id)).map(|v| v.country.clone()) else { continue };
        // Planes come along to ground battles, never the other way round.
        let army = if domains.contains(&Domain::Ground) {
            "tank".to_string()
        } else {
            b.army.clone().unwrap_or_else(|| if domains.contains(&Domain::Naval) { "ship" } else { "air" }.to_string())
        };
        let domain = Domain::from_army(&army);
        let driven = |id: &str, name: Option<&str>| {
            let v = db.by_id(id);
            Driven {
                id: id.to_string(),
                name: v.map(|v| v.display_name()).or(name.map(tidy)).unwrap_or_else(|| id.to_string()),
                br: v.map(|v| v.br_in(mode, domain)),
                score: Score::default(),
            }
        };
        let result = Score { battles: 1, won: u32::from(b.won == Some(true)), lost: u32::from(b.won == Some(false)), ..Default::default() };

        // Everything you had or drove in this battle, with what you did in it.
        let mut all: Vec<Driven> = took.iter().map(|id| driven(id, None)).collect();
        for (id, name) in &spawned {
            if !took.contains(id) {
                all.push(driven(id, Some(name)));
            }
        }
        for d in &mut all {
            if spawned.iter().any(|s| s.0 == d.id) {
                d.score = result.clone();
            }
        }
        let mut score = result.clone();
        for (name, kill) in &b.marks {
            let one = Score { kills: u32::from(*kill), deaths: u32::from(!*kill), ..Default::default() };
            score.add(&one);
            let Some(id) = meant(name, &all, db).map(str::to_string) else { continue };
            let d = all.iter_mut().find(|d| d.id == id).expect("one of them");
            if d.score.battles == 0 {
                d.score = result.clone();
            }
            d.score.add(&one);
        }

        // Something outside the lineup that you did nothing in may not even be from this
        // battle: old recordings kept test flights and the battle before.
        all.retain(|d| took.contains(&d.id) || d.score.kills + d.score.deaths > 0);

        let known = b.lineup.is_some();
        let (mut had, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|d| took.contains(&d.id));
        had.sort_by(|a, b| b.br.unwrap_or(0.0).total_cmp(&a.br.unwrap_or(0.0)).then(a.name.cmp(&b.name)));
        let br = b.br.map(|v| (v * 10.0).round() as f32 / 10.0).or_else(|| had.iter().filter_map(|d| d.br).max_by(f32::total_cmp));

        let i = out.iter().position(|n| n.country == country).unwrap_or_else(|| {
            out.push(Nation { country, lineups: vec![], vehicles: vec![], score: Score::default() });
            out.len() - 1
        });
        let n = &mut out[i];
        n.score.add(&score);
        for d in had.iter().chain(&others).filter(|d| d.score.battles > 0) {
            add_to(&mut n.vehicles, d);
        }
        // The same vehicles at another BR are another lineup: guided weapons, or a change by the game.
        let same = |l: &Lineup| {
            l.army == army && l.br == br && l.known == known && l.vehicles.len() == had.len() && had.iter().all(|d| l.vehicles.iter().any(|x| x.id == d.id))
        };
        let i = n.lineups.iter().position(same).unwrap_or_else(|| {
            n.lineups.push(Lineup { army: army.clone(), br, known, vehicles: vec![], others: vec![], score: Score::default() });
            n.lineups.len() - 1
        });
        let l = &mut n.lineups[i];
        l.score.add(&score);
        had.iter().for_each(|d| add_to(&mut l.vehicles, d));
        others.iter().for_each(|d| add_to(&mut l.others, d));
    }
    let most = |a: &Score, b: &Score| (b.battles, b.kills).cmp(&(a.battles, a.kills));
    for n in &mut out {
        n.lineups.sort_by(|a, b| most(&a.score, &b.score));
        n.vehicles.sort_by(|a, b| most(&a.score, &b.score));
        n.lineups.iter_mut().for_each(|l| l.others.sort_by(|a, b| most(&a.score, &b.score)));
    }
    out.sort_by(|a, b| most(&a.score, &b.score));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battle(lineup: Option<(&[&str], f64)>, won: Option<bool>, spawned: &[(&str, &str)], marks: &[(&str, bool)]) -> Outing {
        Outing {
            army: Some("tank".into()),
            lineup: lineup.map(|l| l.0.iter().map(|v| v.to_string()).collect()),
            br: lineup.map(|l| l.1),
            won,
            spawned: spawned.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            marks: marks.iter().map(|(a, b)| (a.to_string(), *b)).collect(),
        }
    }
    fn of(s: &Score) -> (u32, u32, u32) {
        (s.battles, s.kills, s.deaths)
    }

    #[test]
    fn every_kill_lands_on_its_nation_lineup_and_vehicle() {
        let (xm1, a10, had) = (("tankModels/us_xm1_gm", "XM1 (GM)"), ("a_10a_early", "A-10A"), ("tiger_had_spain", "\u{2584}Tigre HAD-E"));
        let us: &[&str] = &["us_xm1_gm", "a_10a_early"];
        let db = BrDb::bundled();
        let n = nations(
            &[
                battle(Some((us, 9.7)), Some(true), &[xm1, a10], &[("XM1 (GM)", true), ("XM1 (GM)", true), ("XM1 (GM)", false), ("A-10A", true)]),
                // The other order is the same lineup. The game lent you an anti-air.
                battle(Some((&["a_10a_early", "us_xm1_gm"], 9.7)), Some(false), &[xm1, ("tankModels/us_lav_ad", "LAV-AD"), ("tankModels/us_m247", "M247")], &[("XM1 (GM)", false), ("LAV-AD", false), ("LAV-AD", true)]),
                // With guided weapons on the A-10A.
                battle(Some((us, 11.0)), None, &[a10], &[("A-10A", true)]),
                battle(Some((&["germ_leopard_2a4_pzbtl_123", "tiger_had_spain"], 11.3)), None, &[had], &[("\u{25c4}Tigre HAD-E", true)]),
                // No replay: what you spawned.
                battle(None, None, &[xm1, ("dummy_plane", "dummy_plane")], &[]),
                battle(None, None, &[("dummy_plane", "dummy_plane")], &[]),
            ],
            &db,
            GameMode::Realistic,
        );
        assert_eq!(n.iter().map(|n| (n.country.as_str(), of(&n.score))).collect::<Vec<_>>(), [("usa", (4, 5, 3)), ("germany", (1, 1, 0))]);
        assert_eq!((n[0].score.won, n[0].score.lost), (1, 1));
        let l: Vec<_> = n[0].lineups.iter().map(|l| (l.br, l.known, l.vehicles.len(), of(&l.score))).collect();
        assert_eq!(l, [(Some(9.7), true, 2, (2, 4, 3)), (Some(11.0), true, 2, (1, 1, 0)), (Some(9.7), false, 1, (1, 0, 0))]);
        let first = &n[0].lineups[0];
        let by = |id: &str| of(&first.vehicles.iter().find(|v| v.id == id).unwrap().score);
        assert_eq!((by("us_xm1_gm"), by("a_10a_early")), ((2, 2, 2), (1, 1, 0)));
        assert_eq!(first.others.iter().map(|v| (v.id.as_str(), of(&v.score))).collect::<Vec<_>>(), [("us_lav_ad", (1, 1, 1))]);
        assert_eq!(n[0].vehicles.iter().map(|v| (v.name.as_str(), v.br, of(&v.score))).collect::<Vec<_>>()[..2], [("XM1 (GM)", Some(9.7), (3, 2, 2)), ("A-10A", Some(9.7), (2, 2, 0))]);
        // Never spawned, so it isn't among the vehicles you drove, but the lineup shows it.
        assert_eq!((n[1].vehicles.len(), n[1].lineups[0].vehicles.len()), (1, 2));
        assert_eq!(of(&n[1].vehicles[0].score), (1, 1, 0));
    }

    #[test]
    fn a_shortened_name_finds_the_vehicle_you_had() {
        let db = BrDb::bundled();
        let mut b = battle(Some((&["bf-109f-4_usa"], 4.0)), None, &[("bf-109f-4_usa", "\u{2583}Bf\u{a0}109\u{a0}F-4")], &[("\u{2583}Bf\u{a0}109\u{a0}F", true)]);
        b.army = Some("air".into());
        let n = nations(&[b], &db, GameMode::Realistic);
        assert_eq!((n[0].country.as_str(), n[0].lineups[0].army.as_str(), of(&n[0].vehicles[0].score)), ("usa", "air", (1, 1, 0)));
    }
}

//! Parse kill-feed lines from `/hudmsg` such as
//! `=TAG= Carlos (P-51D-5) shot down Hans (Bf 109 G-6)` or
//! `Ivan (Tiger II (H)) destroyed Bob (M4A3E8)`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Destroyed,
    ShotDown,
    SetAfire,
    SeverelyDamaged,
    CriticallyDamaged,
    Crashed,
    Wrecked,
    Achievement,
}

impl Action {
    /// Counts as a kill for K/D purposes.
    pub fn is_kill(self) -> bool {
        matches!(self, Action::Destroyed | Action::ShotDown)
    }
    pub fn is_damage(self) -> bool {
        matches!(self, Action::SetAfire | Action::SeverelyDamaged | Action::CriticallyDamaged)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub player: String,
    pub vehicle: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedEvent {
    pub action: Action,
    pub actor: Actor,
    /// `None` for self-events (crash) or AI targets.
    pub target: Option<Actor>,
    /// Name of an AI target (e.g. "Light tank") when the victim is not a player.
    pub ai_target: Option<String>,
}

const VERBS: &[(&str, Action)] = &[
    (" shot down ", Action::ShotDown),
    (" destroyed ", Action::Destroyed),
    (" set afire ", Action::SetAfire),
    (" severely damaged ", Action::SeverelyDamaged),
    (" critically damaged ", Action::CriticallyDamaged),
];

const SELF_VERBS: &[(&str, Action)] = &[
    (" has crashed", Action::Crashed),
    (" has been wrecked", Action::Wrecked),
    (" has achieved ", Action::Achievement),
    (" has delivered the first strike", Action::Achievement),
];

/// Parse `name (vehicle)` where the vehicle may itself contain parentheses.
pub fn parse_actor(s: &str) -> Option<Actor> {
    let s = s.trim();
    if !s.ends_with(')') {
        return None;
    }
    let bytes: Vec<char> = s.chars().collect();
    let mut depth = 0i32;
    let mut open_idx = None;
    for i in (0..bytes.len()).rev() {
        match bytes[i] {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    open_idx = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let o = open_idx?;
    let player: String = bytes[..o].iter().collect::<String>().trim().to_string();
    let vehicle: String = bytes[o + 1..bytes.len() - 1].iter().collect::<String>().trim().to_string();
    if player.is_empty() || vehicle.is_empty() {
        return None;
    }
    // A bare AI vehicle with a year in its name, "T-64A (1971)", is not a player
    // called "T-64A" in a vehicle called "1971": every real vehicle name has a
    // letter in it (seen in real battles).
    if !vehicle.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(Actor { player, vehicle })
}

/// The game's own warning about your engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overheat {
    Water,
    Oil,
}

/// "Water overheated" / "Oil overheated": the game's warning about your own
/// engine, not a kill-feed line. English client text.
pub fn overheat(msg: &str) -> Option<Overheat> {
    match msg.trim().trim_end_matches('.') {
        "Water overheated" => Some(Overheat::Water),
        "Oil overheated" => Some(Overheat::Oil),
        _ => None,
    }
}

/// A name without the icon characters the game puts around some of them, which
/// change from one battle to the next.
pub fn tidy(name: &str) -> String {
    name.replace('\u{a0}', " ").chars().filter(|c| !crate::config::is_icon(*c)).collect::<String>().trim().to_string()
}

/// Drones, as the feed spells them. A tank sends one up to look around or as a streak
/// reward: losing one is not a death, and shooting one down is not a kill.
pub const DRONES: [&str; 5] = ["Recon Micro", "UAV Raven's Eye", "MQ-1", "Orion", "Wing Loong I"];

pub fn is_drone(vehicle: &str) -> bool {
    DRONES.contains(&vehicle)
}

/// The same for the game's own ids ("ucav_recon_micro", "uav_quadcopter").
pub fn is_drone_id(id: &str) -> bool {
    let id = id.rsplit('/').next().unwrap_or(id);
    id.starts_with("ucav_") || id.starts_with("uav_")
}

/// Who left, in "[HookR] RushingHook has disconnected from the game."
pub fn disconnected(msg: &str) -> Option<&str> {
    let who = msg.trim().trim_end_matches('.').strip_suffix(" has disconnected from the game")?.trim();
    (!who.is_empty()).then_some(who)
}

/// Whether the feed's shorter name can stand for this vehicle ("P-51D" for the
/// P-51D-20-NA, but "M1" not for the M1128). Both without icons.
pub fn short_for(feed: &str, full: &str) -> bool {
    full.strip_prefix(feed).is_some_and(|rest| !feed.is_empty() && !rest.starts_with(char::is_alphanumeric))
}

/// A medal line: `X (vehicle) has achieved "Tank Rescuer: x2"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Medal {
    pub name: String,
    /// The count the game puts behind it (`x2`), 1 without one.
    pub times: u32,
}

pub fn medal(raw: &str) -> Option<Medal> {
    if raw.contains(" has delivered the first strike") {
        return Some(Medal { name: "First strike".into(), times: 1 });
    }
    let quoted = raw.split_once(" has achieved ")?.1.trim().trim_end_matches('.').trim_matches('"');
    let text = quoted.trim_end_matches('!').trim_end();
    let (name, times) = match text.rsplit_once(" x") {
        Some((name, n)) if n.parse::<u32>().is_ok() => (name, n.parse().unwrap_or(1)),
        _ => (text, 1),
    };
    let name = name.trim().trim_end_matches(':').trim_end_matches('!').trim();
    (!name.is_empty()).then(|| Medal { name: name.to_string(), times })
}

/// Lines where the game failed to localise a message and leaked the raw key,
/// e.g. `RushingHooktd! kd?NET_PLAYER_DISCONNECT_FROM_GAME`. Not worth showing.
pub fn is_untranslated(msg: &str) -> bool {
    msg.contains("kd?")
        || msg.split_whitespace().any(|w| {
            let w = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            // Long enough and underscore-heavy so nicknames like XX_SNIPER_XX pass.
            w.len() >= 16 && w.matches('_').count() >= 3 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        })
}

pub fn parse(msg: &str) -> Option<FeedEvent> {
    let msg = msg.trim().trim_end_matches('.');

    for (verb, action) in SELF_VERBS {
        if let Some(i) = msg.find(verb) {
            if let Some(actor) = parse_actor(&msg[..i]) {
                return Some(FeedEvent { action: *action, actor, target: None, ai_target: None });
            }
        }
    }

    // Try every occurrence of every verb; the first split where the left side is
    // a valid "name (vehicle)" wins. Handles names/vehicles containing verbs.
    for (verb, action) in VERBS {
        let mut start = 0;
        while let Some(rel) = msg[start..].find(verb) {
            let i = start + rel;
            let (left, right) = (&msg[..i], &msg[i + verb.len()..]);
            if let Some(actor) = parse_actor(left) {
                let target = parse_actor(right);
                let ai_target = if target.is_none() { Some(right.trim().to_string()) } else { None };
                return Some(FeedEvent { action: *action, actor, target, ai_target });
            }
            start = i + verb.len();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_medals() {
        // Real lines of 2026-12.
        let m = |s: &str| medal(&format!("Carlos (M1) {s}")).map(|m| (m.name, m.times));
        let is = |name: &str, n| Some((name.to_string(), n));
        assert_eq!(m(r#"has achieved "Tank Rescuer: x3""#), is("Tank Rescuer", 3));
        assert_eq!(m(r#"has achieved "Shadow strike streak: x4!""#), is("Shadow strike streak", 4));
        assert_eq!(m(r#"has achieved "Supporting Fire x1""#), is("Supporting Fire", 1));
        assert_eq!(m(r#"has achieved "Double strike!""#), is("Double strike", 1));
        assert_eq!(m(r#"has achieved "Eye for Eye""#), is("Eye for Eye", 1));
        assert_eq!(m("has delivered the first strike!"), is("First strike", 1));
        assert_eq!(m("destroyed Ivan (T-80B)"), None);
    }

    #[test]
    fn simple_kill() {
        let e = parse("Carlos (P-51D-5) shot down Hans (Bf 109 G-6)").unwrap();
        assert_eq!(e.action, Action::ShotDown);
        assert_eq!(e.actor.player, "Carlos");
        assert_eq!(e.actor.vehicle, "P-51D-5");
        assert_eq!(e.target.unwrap().vehicle, "Bf 109 G-6");
    }

    #[test]
    fn nested_parentheses_and_tags() {
        let e = parse("=ABC= Ivan (Tiger II (H)) destroyed ^GR^ Bob (M4A3 (76) W)").unwrap();
        assert_eq!(e.actor.player, "=ABC= Ivan");
        assert_eq!(e.actor.vehicle, "Tiger II (H)");
        let t = e.target.unwrap();
        assert_eq!(t.player, "^GR^ Bob");
        assert_eq!(t.vehicle, "M4A3 (76) W");
    }

    #[test]
    fn self_events_and_ai() {
        let e = parse("Bob (Yak-3) has crashed.").unwrap();
        assert_eq!(e.action, Action::Crashed);
        assert!(e.target.is_none());
        let e = parse("Bob (Pz.IV H) destroyed Light tank").unwrap();
        assert_eq!(e.ai_target.as_deref(), Some("Light tank"));
        let e = parse("Bob (Pz.IV H) set afire Al (T-34 (1941))").unwrap();
        assert!(e.action.is_damage());
        assert_eq!(e.target.unwrap().vehicle, "T-34 (1941)");
        // A real line: an AI tank whose name ends in its year.
        let e = parse("=25FS= Bob (Leopard 2 (PzBtl 123)) destroyed T-64A (1971)").unwrap();
        assert!(e.target.is_none());
        assert_eq!(e.ai_target.as_deref(), Some("T-64A (1971)"));
        assert_eq!(e.actor.vehicle, "Leopard 2 (PzBtl 123)");
        assert!(parse("T-64A (1971) destroyed Bob (Leopard 1)").is_none_or(|e| e.actor.player != "T-64A"));
    }

    #[test]
    fn knows_the_drones() {
        let db = crate::brdb::BrDb::bundled();
        for v in DRONES {
            let r = db.resolve(v, crate::brdb::GameMode::Realistic, None).unwrap();
            assert!(is_drone_id(&r.id), "{v}: {}", r.id);
        }
        assert!(!is_drone_id("tankModels/us_xm1_gm") && !is_drone("M1 Abrams"));
        assert_eq!(disconnected("[HookR] RushingHook has disconnected from the game."), Some("[HookR] RushingHook"));
        assert_eq!(disconnected("Bob (M1) destroyed Ivan (T-80B)"), None);
    }

    #[test]
    fn rejects_noise() {
        assert!(parse("Team A has captured point B").is_none());
    }

    #[test]
    fn spots_untranslated_keys() {
        // Seen in a real battle (2026-12-10).
        assert!(is_untranslated("RushingHooktd! kd?NET_PLAYER_DISCONNECT_FROM_GAME"));
        assert!(!is_untranslated("[HookR] RushingHook has disconnected from the game."));
        assert_eq!(overheat("Water overheated"), Some(Overheat::Water));
        assert_eq!(overheat("Oil overheated"), Some(Overheat::Oil));
        assert_eq!(overheat("Lauchi137#1 (Bf 109 F) has crashed."), None);
        assert!(!is_untranslated("=GRMIO= Joao (Pz.IV H) destroyed Jim (M24)"));
        assert!(!is_untranslated("Bob (M4A1 (76) W) destroyed Max (Jagdpanzer IV)"));
        assert!(!is_untranslated("XX_SNIPER_XX (F-16A) shot down Fritz (MiG-23ML)"));
    }
}

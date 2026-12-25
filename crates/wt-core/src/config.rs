use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::brdb::GameMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Base URL of the game's telemetry server.
    pub game_url: String,
    /// Port for the companion's own dashboard / phone map server.
    pub server_port: u16,
    /// Listen on the whole LAN so a phone or tablet can open the map and gauges.
    pub lan_access: bool,
    /// Your in-game nickname exactly as it appears in the kill feed (without squadron tag).
    pub player_name: String,
    /// Friends / squadmates: always treated as your team in the lineup tracker.
    pub friends: Vec<String>,
    pub mode: GameMode,
    /// Manually set lineup BR (the matchmaker uses your lineup's highest BR,
    /// which the API can't see). `None` = use the highest vehicle you spawned in.
    pub lineup_br_override: Option<f32>,
    pub alerts: AlertConfig,
    pub discord: DiscordConfig,
    pub lights: LightsConfig,
    pub translator: TranslatorConfig,
    pub overlay: OverlayConfig,
    pub voice: VoiceConfig,
    /// Save every raw 8111 response during battles to `captures/` (for debugging
    /// and for building test fixtures; replay with `wt-mock --replay`).
    pub raw_capture: bool,
    /// Desktop app: show the dashboard when the app starts.
    pub open_dashboard_on_start: bool,
    /// Desktop app: start with Windows (in the tray).
    pub start_with_windows: bool,
    /// Desktop app: install new versions by itself, never during a battle.
    pub auto_update: bool,
    /// Look up ground maps on ThunderSpots (thunderspots.com) for the best spots.
    pub thunderspots: bool,
    /// Show WarDevOps' in-game pictures of positions under the map.
    pub prints: bool,
    /// Show the War Thunder Wiki's pictures of your vehicles in Stats.
    pub vehicle_pictures: bool,
    /// Read who won from the replay the game saves of each battle.
    pub replay_results: bool,
    /// Ask the game's server who won the battles you left before the end.
    pub server_results: bool,
    /// Where those replays are. Empty: the companion looks for the game itself.
    pub replay_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            game_url: wt_api::DEFAULT_BASE_URL.to_string(),
            server_port: 8112,
            lan_access: true,
            player_name: String::new(),
            friends: vec![],
            mode: GameMode::Realistic,
            lineup_br_override: None,
            alerts: AlertConfig::default(),
            discord: DiscordConfig::default(),
            lights: LightsConfig::default(),
            translator: TranslatorConfig::default(),
            overlay: OverlayConfig::default(),
            voice: VoiceConfig::default(),
            raw_capture: false,
            open_dashboard_on_start: true,
            start_with_windows: false,
            auto_update: true,
            thunderspots: true,
            prints: true,
            vehicle_pictures: true,
            replay_results: true,
            server_results: true,
            replay_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertConfig {
    pub water_temp_warn_c: f64,
    pub oil_temp_warn_c: f64,
    /// Default continuous-WEP warning when no per-aircraft limit is known.
    pub wep_warn_s: f64,
    /// Per-vehicle overrides, keyed by vehicle id (e.g. "p-51d-5").
    pub per_vehicle: HashMap<String, VehicleAlerts>,
    /// Warn when remaining fuel time < time to base × this factor.
    pub fuel_margin: f64,
    pub sound: bool,
    /// Your tank is on fire, or its first stage runs low.
    pub tank: bool,
    /// An enemy plane or helicopter shows up in the kill feed while you are in a tank.
    pub enemy_air: bool,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            water_temp_warn_c: 110.0,
            oil_temp_warn_c: 95.0,
            wep_warn_s: 240.0,
            per_vehicle: HashMap::new(),
            fuel_margin: 1.5,
            sound: true,
            tank: true,
            enemy_air: true,
        }
    }
}

/// The overlay says the verdict and the alerts out loud.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub enabled: bool,
    /// 0 to 1.
    pub volume: f64,
    pub verdict: bool,
    pub alerts: bool,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self { enabled: false, volume: 0.8, verdict: true, alerts: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VehicleAlerts {
    pub water_temp_warn_c: Option<f64>,
    pub oil_temp_warn_c: Option<f64>,
    pub wep_limit_s: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordConfig {
    pub enabled: bool,
    pub webhook_url: String,
    /// Shown as the webhook's username.
    pub bot_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LightsConfig {
    /// Wooting keyboards via the Wooting RGB SDK DLL (Windows).
    pub wooting: bool,
    pub wooting_dll: String,
    /// Any HTTP endpoint (e.g. a Home Assistant webhook) that receives
    /// `{"state": "hit" | "overheat" | "low_fuel" | "wep" | "idle"}`.
    pub webhook: bool,
    pub webhook_url: String,
}

impl Default for LightsConfig {
    fn default() -> Self {
        Self {
            wooting: false,
            wooting_dll: "wooting-rgb-sdk.dll".into(),
            webhook: false,
            webhook_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TranslatorProvider {
    #[default]
    None,
    LibreTranslate,
    DeepL,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslatorConfig {
    pub provider: TranslatorProvider,
    /// LibreTranslate server URL (e.g. https://libretranslate.com or your own).
    pub url: String,
    pub api_key: String,
    /// Target language code, e.g. "en" or "pt".
    pub target: String,
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        Self {
            provider: TranslatorProvider::None,
            url: "https://libretranslate.com".into(),
            api_key: String::new(),
            target: "en".into(),
        }
    }
}

impl TranslatorConfig {
    /// Why nothing can be translated with these settings.
    pub fn problem(&self) -> Option<&'static str> {
        match self.provider {
            _ if !self.api_key.trim().is_empty() => None,
            TranslatorProvider::LibreTranslate if self.url.contains("//libretranslate.com") => Some("libretranslate.com needs an API key"),
            TranslatorProvider::DeepL => Some("DeepL needs an API key"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub show_tier: bool,
    pub show_alerts: bool,
    pub show_flight: bool,
    pub show_fuel: bool,
    pub show_lineup: bool,
    pub show_chat: bool,
    pub scale: f64,
    /// Background opacity of the widgets, 0.3 to 1.
    pub opacity: f64,
    /// Screen edge the widget column sits on: "left" or "right".
    pub anchor: String,
    /// Where the column starts in a tank or ship, in percent of the screen height
    /// from the top: above the active order, which stands on the game's chat.
    pub top_pct_ground: f64,
    /// Its name until 0.3.7, when it started on the order. Only read (see
    /// [`Config::from_json`]).
    #[serde(skip_serializing)]
    pub top_pct: Option<f64>,
    /// The same while you fly: below the game's flight instruments and the order.
    pub top_pct_air: f64,
    /// ThunderSpots best spots for your side, for the first minutes of a battle.
    pub show_spots: bool,
    /// What is wrong with your tank: parts out, repair time, lost crew. Hidden while
    /// nothing is.
    pub show_tank: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            show_tier: true,
            show_alerts: true,
            show_flight: true,
            show_fuel: true,
            show_lineup: false,
            show_chat: true,
            scale: 1.0,
            opacity: 0.8,
            anchor: "left".into(),
            top_pct_ground: 6.0,
            top_pct: None,
            top_pct_air: 60.0,
            show_spots: true,
            show_tank: true,
        }
    }
}

/// Data folder: `%APPDATA%\wt-companion` (`WTC_DATA_DIR` overrides it, for tests
/// and replays that must not touch your real stats).
pub fn app_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("WTC_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("wt-companion")
}

impl Config {
    pub fn path() -> PathBuf {
        app_dir().join("config.json")
    }

    pub fn load_or_default() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| Self::from_json(&s).ok())
            .unwrap_or_default()
    }

    /// A saved config, also one from an older version. Every version saved the overlay's
    /// height, chosen or not, so one that was the default then gets today's. On the right
    /// edge it stays: the hit camera is up there.
    fn from_json(s: &str) -> serde_json::Result<Self> {
        let mut c: Self = serde_json::from_str(s)?;
        if let Some(old) = c.overlay.top_pct.take() {
            if c.overlay.anchor == "right" || ![38.0, 50.0].contains(&old) {
                c.overlay.top_pct_ground = old;
            }
        }
        Ok(c)
    }

    pub fn save(&self) -> Result<()> {
        let p = Self::path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn is_me(&self, name: &str) -> bool {
        !self.player_name.is_empty() && strip_tag(name).eq_ignore_ascii_case(self.player_name.trim())
    }

    pub fn is_friend(&self, name: &str) -> bool {
        let n = strip_tag(name);
        self.friends.iter().any(|f| f.trim().eq_ignore_ascii_case(n))
    }
}

/// The nickname alone: without the squadron tag in front (`=ABC=`, `[ABC]`, `┾ABC┿`,
/// `.ABC.`: any pair of marks, then a space) and the game's icons. Medal lines put an
/// icon where a tag opens: `⋇ ABC^ ⋇Name` is `^ABC^ ⋇Name`.
pub fn strip_tag(name: &str) -> &str {
    let mark = |c: char| !c.is_alphanumeric();
    let bare = |s: &str| -> usize { s.trim_start_matches(|c: char| is_icon(c) || c.is_whitespace()).len() };
    let n = name.trim();
    let after_icon = &n[n.len() - bare(n)..];
    let icon_first = n.starts_with('⋇') && n.chars().nth(1).is_some_and(char::is_whitespace);
    let word = if icon_first { after_icon } else { n };
    let rest = word.split_once(' ').filter(|(tag, _)| {
        let mut c = tag.chars();
        let opens = icon_first || c.next().is_some_and(mark);
        opens && c.next_back().is_some_and(mark) && tag.chars().any(char::is_alphanumeric)
    });
    let trim = |s: &'_ str| -> (usize, usize) {
        let front = s.len() - bare(s);
        (front, s.trim_end_matches(|c: char| is_icon(c) || c.is_whitespace()).len())
    };
    for s in [rest.map(|r| r.1), Some(n)].into_iter().flatten() {
        let (from, to) = trim(s);
        if from < to {
            return &s[from..to];
        }
    }
    n
}

/// Characters the game draws as icons in names.
pub fn is_icon(c: char) -> bool {
    matches!(c, '\u{2190}'..='\u{2bff}' | '\u{e000}'..='\u{f8ff}' | '\u{1f000}'..='\u{1faff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_height_from_an_older_config() {
        let ground = |s: &str| Config::from_json(s).unwrap().overlay.top_pct_ground;
        // Chosen by the player: kept.
        assert_eq!(ground(r#"{"overlay":{"top_pct":45.0}}"#), 45.0);
        // The defaults of older versions, on the game's active order: moved off it.
        assert_eq!(ground(r#"{"overlay":{"top_pct":50.0}}"#), 6.0);
        assert_eq!(ground(r#"{"overlay":{"top_pct":38.0,"anchor":"left"}}"#), 6.0);
        assert_eq!(ground(r#"{"overlay":{"top_pct":50.0,"anchor":"right"}}"#), 50.0);
        assert_eq!(ground("{}"), 6.0);
        // Once saved, 50 is what the player wants.
        let mut c = Config::from_json(r#"{"overlay":{"top_pct":50.0}}"#).unwrap();
        c.overlay.top_pct_ground = 50.0;
        let saved = serde_json::to_string(&c).unwrap();
        assert!(!saved.contains("\"top_pct\""));
        assert_eq!(ground(&saved), 50.0);
        assert_eq!(c.overlay.top_pct_air, 60.0);
    }

    #[test]
    fn knows_when_the_translator_lacks_a_key() {
        let t = |provider, url: &str, key: &str| TranslatorConfig { provider, url: url.into(), api_key: key.into(), ..Default::default() }.problem();
        use TranslatorProvider::*;
        assert!(t(LibreTranslate, "https://libretranslate.com", "").is_some());
        assert!(t(LibreTranslate, "https://libretranslate.com/", "k").is_none());
        // Your own server may not ask for one.
        assert!(t(LibreTranslate, "http://localhost:5000", "").is_none());
        assert!(t(DeepL, "https://libretranslate.com", " ").is_some());
        assert!(t(None, "https://libretranslate.com", "").is_none());
    }

    #[test]
    fn strips_squad_tags() {
        assert_eq!(strip_tag("=ABC= Carlos"), "Carlos");
        assert_eq!(strip_tag("^GRMIO^ Carlos"), "Carlos");
        assert_eq!(strip_tag("[TAG] Name"), "Name");
        assert_eq!(strip_tag("Plain"), "Plain");
        assert_eq!(strip_tag("-_-"), "-_-");
        // The shapes of 2026-12's real battles.
        for (raw, name) in [
            ("┾123rd┿ Bob", "Bob"),
            ("╔ABCD╕ Bob Two", "Bob Two"),
            ("═AB6║ Bob", "Bob"),
            (".A4B. Bob", "Bob"),
            (".__A__. Bob_two", "Bob_two"),
            ("-ABC*- Bob", "Bob"),
            ("=aBCDa= ⋇Bob", "Bob"),
            ("⋇Bob", "Bob"),
            ("⋇\u{a0}ABCDE^ ⋇Bob", "Bob"),
            ("⋇\u{a0}A12* Bob Two", "Bob Two"),
            ("=4ABCD= -BOB TWO-", "-BOB TWO-"),
            // Names of their own, not tags.
            ("-AB-Carlos", "-AB-Carlos"),
            ("_B7_", "_B7_"),
            ("---carlos---", "---carlos---"),
            ("-C a r l o s-", "-C a r l o s-"),
            ("Old Carlos", "Old Carlos"),
        ] {
            assert_eq!(strip_tag(raw), name, "{raw}");
        }
    }
}

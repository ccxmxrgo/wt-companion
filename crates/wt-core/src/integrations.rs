//! Outbound integrations: Discord match summaries, RGB / smart lights, chat
//! translation.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::{DiscordConfig, LightsConfig, TranslatorConfig, TranslatorProvider};

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(8)).build().expect("http")
}

// ---------------------------------------------------------------- Discord

#[derive(Debug, Clone, Serialize)]
pub struct MatchSummary {
    pub player: String,
    pub army: Option<String>,
    pub vehicles: Vec<(String, Option<f32>)>,
    pub duration_s: f64,
    pub kills: usize,
    pub deaths: usize,
    pub tier_label: String,
    pub killed_by: Vec<String>,
    pub victims: Vec<String>,
}

pub async fn post_discord(cfg: &DiscordConfig, s: &MatchSummary) -> Result<()> {
    if !cfg.enabled || cfg.webhook_url.is_empty() {
        return Ok(());
    }
    let vehicles = if s.vehicles.is_empty() {
        "—".to_string()
    } else {
        s.vehicles
            .iter()
            .map(|(n, br)| match br {
                Some(b) => format!("{n} ({b:.1})"),
                None => n.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mins = s.duration_s / 60.0;
    let colour = if s.kills > s.deaths { 0x2ecc71 } else if s.kills == s.deaths { 0xf1c40f } else { 0xe74c3c };
    let mut fields = vec![
        json!({"name": "Vehicles", "value": vehicles, "inline": false}),
        json!({"name": "Kills / Deaths", "value": format!("{} / {}", s.kills, s.deaths), "inline": true}),
        json!({"name": "Duration", "value": format!("{mins:.0} min"), "inline": true}),
        json!({"name": "Matchmaking", "value": s.tier_label, "inline": false}),
    ];
    if !s.victims.is_empty() {
        fields.push(json!({"name": "Destroyed", "value": s.victims.join("\n"), "inline": true}));
    }
    if !s.killed_by.is_empty() {
        fields.push(json!({"name": "Killed by", "value": s.killed_by.join("\n"), "inline": true}));
    }
    let title = match s.army.as_deref() {
        Some("air") => "✈️ Air battle finished",
        Some("tank") => "🛡️ Ground battle finished",
        Some("ship") => "⚓ Naval battle finished",
        _ => "Battle finished",
    };
    let body = json!({
        "username": if cfg.bot_name.is_empty() { "WT Companion" } else { cfg.bot_name.as_str() },
        "embeds": [{
            "title": title,
            "description": format!("**{}**", s.player),
            "color": colour,
            "fields": fields,
            "timestamp": chrono::Utc::now().to_rfc3339(),
        }]
    });
    let r = http().post(&cfg.webhook_url).json(&body).send().await?;
    if !r.status().is_success() {
        bail!("discord webhook returned {}", r.status());
    }
    Ok(())
}

// ---------------------------------------------------------------- Lights

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LightState {
    Idle,
    Wep,
    LowFuel,
    Overheat,
    Hit,
}

impl LightState {
    fn rgb(self) -> Option<(u8, u8, u8)> {
        match self {
            LightState::Idle => None,
            LightState::Wep => Some((0, 120, 255)),
            LightState::LowFuel => Some((255, 170, 0)),
            LightState::Overheat => Some((255, 70, 0)),
            LightState::Hit => Some((255, 0, 0)),
        }
    }
}

/// Wooting RGB SDK, loaded at runtime so the app still runs without it.
/// Get the DLL from github.com/WootingKb/wooting-rgb-sdk/releases.
pub struct Wooting {
    lib: libloading::Library,
}

const WOOTING_ROWS: u8 = 6;
const WOOTING_COLS: u8 = 21;

impl Wooting {
    pub fn load(path: &str) -> Result<Self> {
        // SAFETY: loading a vendor DLL; symbols are checked before use.
        let lib = unsafe { libloading::Library::new(path)? };
        let w = Self { lib };
        if !w.connected() {
            bail!("no Wooting keyboard connected");
        }
        Ok(w)
    }

    fn connected(&self) -> bool {
        unsafe {
            self.lib
                .get::<unsafe extern "C" fn() -> bool>(b"wooting_rgb_kbd_connected\0")
                .map(|f| f())
                .unwrap_or(false)
        }
    }

    pub fn fill(&self, r: u8, g: u8, b: u8) -> Result<()> {
        unsafe {
            let set = self
                .lib
                .get::<unsafe extern "C" fn(u8, u8, u8, u8, u8) -> bool>(b"wooting_rgb_array_set_single\0")?;
            let update = self.lib.get::<unsafe extern "C" fn() -> bool>(b"wooting_rgb_array_update_keyboard\0")?;
            for row in 0..WOOTING_ROWS {
                for col in 0..WOOTING_COLS {
                    set(row, col, r, g, b);
                }
            }
            update();
        }
        Ok(())
    }

    /// Give control back to the keyboard's own profile.
    pub fn reset(&self) {
        unsafe {
            if let Ok(f) = self.lib.get::<unsafe extern "C" fn() -> bool>(b"wooting_rgb_reset_rgb\0") {
                f();
            }
        }
    }
}

impl Drop for Wooting {
    fn drop(&mut self) {
        self.reset();
    }
}

#[derive(Default)]
pub struct Lights {
    wooting: Option<Wooting>,
    wooting_error: Option<String>,
    current: Option<LightState>,
    loaded_for: Option<String>,
}

impl Lights {
    pub fn status(&self) -> serde_json::Value {
        json!({
            "wooting_connected": self.wooting.is_some(),
            "wooting_error": self.wooting_error,
            "state": self.current,
        })
    }

    pub async fn apply(&mut self, cfg: &LightsConfig, state: LightState, blink_on: bool) {
        // (Re)load the Wooting SDK when enabled.
        if cfg.wooting {
            if self.loaded_for.as_deref() != Some(cfg.wooting_dll.as_str()) {
                self.loaded_for = Some(cfg.wooting_dll.clone());
                // Releases ship the 64-bit DLL under either name.
                let loaded = Wooting::load(&cfg.wooting_dll).or_else(|e| {
                    if cfg.wooting_dll == "wooting-rgb-sdk.dll" {
                        Wooting::load("wooting-rgb-sdk64.dll")
                    } else {
                        Err(e)
                    }
                });
                match loaded {
                    Ok(w) => {
                        self.wooting = Some(w);
                        self.wooting_error = None;
                    }
                    Err(e) => {
                        self.wooting = None;
                        self.wooting_error = Some(e.to_string());
                    }
                }
            }
        } else if self.wooting.is_some() {
            self.wooting = None;
            self.loaded_for = None;
        }

        if let Some(w) = &self.wooting {
            match state.rgb() {
                // Hits blink; other states are solid.
                Some((r, g, b)) if state != LightState::Hit || blink_on => {
                    let _ = w.fill(r, g, b);
                }
                Some(_) => {
                    let _ = w.fill(0, 0, 0);
                }
                None if self.current != Some(LightState::Idle) => w.reset(),
                None => {}
            }
        }

        if self.current != Some(state) {
            self.current = Some(state);
            if cfg.webhook && !cfg.webhook_url.is_empty() {
                let url = cfg.webhook_url.clone();
                tokio::spawn(async move {
                    let _ = http().post(url).json(&json!({ "state": state })).send().await;
                });
            }
        }
    }
}

// ---------------------------------------------------------------- Translator

#[derive(Default)]
pub struct Translator {
    cache: HashMap<String, Option<String>>,
}

/// Cheap check for whether a message is worth translating: contains letters from
/// a non-Latin script, or Latin text with accents typical of other languages.
pub fn looks_foreign(s: &str, target: &str) -> bool {
    if target != "en" {
        // The provider tells us when the text is already in the target language.
        return s.chars().any(char::is_alphabetic);
    }
    let non_latin = s.chars().any(|c| c.is_alphabetic() && !c.is_ascii() && !('\u{00C0}'..='\u{024F}').contains(&c));
    if non_latin {
        return true;
    }
    // Latin script with accents (pt, es, de, pl...) when the target is English.
    s.chars().any(|c| ('\u{00C0}'..='\u{024F}').contains(&c))
}

impl Translator {
    pub async fn translate(&mut self, cfg: &TranslatorConfig, text: &str) -> Option<String> {
        if cfg.provider == TranslatorProvider::None || text.trim().is_empty() {
            return None;
        }
        if let Some(c) = self.cache.get(text) {
            return c.clone();
        }
        let res = match cfg.provider {
            TranslatorProvider::LibreTranslate => libre(cfg, text).await,
            TranslatorProvider::DeepL => deepl(cfg, text).await,
            TranslatorProvider::None => Ok(None),
        };
        let out = match res {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("translate failed: {e}");
                None
            }
        };
        if self.cache.len() > 2000 {
            self.cache.clear();
        }
        self.cache.insert(text.to_string(), out.clone());
        out
    }
}

async fn libre(cfg: &TranslatorConfig, text: &str) -> Result<Option<String>> {
    let mut body = json!({"q": text, "source": "auto", "target": cfg.target, "format": "text"});
    if !cfg.api_key.is_empty() {
        body["api_key"] = json!(cfg.api_key);
    }
    let url = format!("{}/translate", cfg.url.trim_end_matches('/'));
    let v: serde_json::Value = http().post(url).json(&body).send().await?.error_for_status()?.json().await?;
    let detected = v.pointer("/detectedLanguage/language").and_then(|x| x.as_str()).unwrap_or("");
    if detected == cfg.target {
        return Ok(None);
    }
    Ok(v.get("translatedText").and_then(|x| x.as_str()).map(str::to_string))
}

async fn deepl(cfg: &TranslatorConfig, text: &str) -> Result<Option<String>> {
    let host = if cfg.api_key.ends_with(":fx") { "api-free.deepl.com" } else { "api.deepl.com" };
    let v: serde_json::Value = http()
        .post(format!("https://{host}/v2/translate"))
        .header("Authorization", format!("DeepL-Auth-Key {}", cfg.api_key))
        .json(&json!({"text": [text], "target_lang": cfg.target.to_uppercase()}))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let t = &v["translations"][0];
    let detected = t["detected_source_language"].as_str().unwrap_or("").to_lowercase();
    if detected == cfg.target.to_lowercase() {
        return Ok(None);
    }
    Ok(t["text"].as_str().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_detection() {
        assert!(looks_foreign("привет всем", "en"));
        assert!(looks_foreign("你好", "en"));
        assert!(looks_foreign("vamos lá, pessoal", "en"));
        assert!(!looks_foreign("go to B", "en"));
    }

    #[test]
    fn light_priority() {
        assert!(LightState::Hit > LightState::Overheat);
        assert!(LightState::Overheat > LightState::LowFuel);
        assert!(LightState::LowFuel > LightState::Wep);
    }
}

//! When the desktop app may install an update by itself, and what it remembers
//! about the last time it did. The shell (`src-tauri`) downloads and installs.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// After start, an update may go in even with the game open: you just launched
/// the app, so a restart interrupts nothing.
pub const JUST_STARTED: Duration = Duration::from_secs(120);
/// Later on, only once the game has been closed this long. Its API also stops
/// answering for a few seconds on loading screens.
pub const GAME_CLOSED: Duration = Duration::from_secs(60);

const TRIED_FILE: &str = "update-tried.json";

/// The parts of a snapshot the decision needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Moment {
    pub connected: bool,
    pub in_battle: bool,
}

impl Moment {
    /// None until the engine has published its first snapshot.
    pub fn from_snapshot(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }
}

/// May the app restart into the update now? Never in a battle, nor while `busy`
/// (moving widgets, measuring a test flight, using the dashboard).
pub fn may_install(m: Moment, busy: bool, uptime: Duration, game_closed: Duration) -> bool {
    if m.in_battle || busy {
        return false;
    }
    uptime <= JUST_STARTED || (!m.connected && game_closed >= GAME_CLOSED)
}

/// Written just before an automatic install. If the old version starts again, the
/// install failed: it isn't repeated on every start, the update button stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tried {
    pub version: String,
    /// The dashboard was open, so the new version opens it again.
    pub dashboard_open: bool,
}

impl Tried {
    pub fn load(dir: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(dir.join(TRIED_FILE)).ok()?).ok()
    }

    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(TRIED_FILE), serde_json::to_string(self)?)?;
        Ok(())
    }

    /// Called at start: if `running` is the version that was being installed, it
    /// worked. Forgets the attempt and returns it.
    pub fn finished(dir: &Path, running: &str) -> Option<Self> {
        let t = Self::load(dir).filter(|t| t.version == running)?;
        let _ = std::fs::remove_file(dir.join(TRIED_FILE));
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;
    const CLOSED: Moment = Moment { connected: false, in_battle: false };
    const HANGAR: Moment = Moment { connected: true, in_battle: false };
    const BATTLE: Moment = Moment { connected: true, in_battle: true };

    #[test]
    fn never_in_a_battle_or_while_busy() {
        assert!(!may_install(BATTLE, false, S(10), S(0)));
        assert!(!may_install(BATTLE, false, S(9000), S(0)));
        assert!(!may_install(HANGAR, true, S(10), S(0)));
        assert!(!may_install(CLOSED, true, S(9000), S(600)));
    }

    #[test]
    fn right_after_start_or_once_the_game_is_closed() {
        assert!(may_install(CLOSED, false, S(10), S(10)));
        assert!(may_install(HANGAR, false, S(10), S(0)));
        // Between battles the game is still open: wait.
        assert!(!may_install(HANGAR, false, S(9000), S(0)));
        // A loading screen, not a closed game.
        assert!(!may_install(CLOSED, false, S(9000), S(8)));
        assert!(may_install(CLOSED, false, S(9000), S(60)));
    }

    #[test]
    fn reads_the_snapshot() {
        assert_eq!(Moment::from_snapshot("{}"), None);
        assert_eq!(Moment::from_snapshot(r#"{"connected":true,"in_battle":true,"army":"air"}"#), Some(BATTLE));
    }

    #[test]
    fn a_failed_install_is_remembered_and_a_finished_one_forgotten() {
        let dir = std::env::temp_dir().join(format!("wtc-update-{}", std::process::id()));
        let t = Tried { version: "0.3.0".into(), dashboard_open: false };
        t.save(&dir).unwrap();
        // The old version came back: still there.
        assert_eq!(Tried::finished(&dir, "0.2.9"), None);
        assert_eq!(Tried::load(&dir), Some(t.clone()));
        assert_eq!(Tried::finished(&dir, "0.3.0"), Some(t));
        assert_eq!(Tried::load(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

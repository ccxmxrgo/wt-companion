//! Raw capture: saves every response the game's 8111 server sends during a
//! battle, byte for byte, so a real battle can be replayed (`wt-mock --replay`)
//! and turned into parser fixtures. Format: see [`wt_api::capture`].
//!
//! One folder per battle under `%APPDATA%\wt-companion\captures\`. Identical
//! consecutive bodies from the same endpoint are skipped to keep files small.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use anyhow::Result;
use wt_api::capture::{Entry, FILE_NAME, MAP_IMAGE};

use crate::config::app_dir;

/// Stop writing a capture past this size (a very long battle at 5 Hz).
const MAX_BYTES: u64 = 500 * 1024 * 1024;

pub fn captures_dir() -> PathBuf {
    app_dir().join("captures")
}

/// The capture folders in `root`, without the one being written.
fn finished(root: &Path, active: Option<&Path>) -> Vec<PathBuf> {
    let dirs = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path());
    // Only what this app wrote: a folder with a capture file in it.
    dirs.filter(|d| d.join(FILE_NAME).is_file() && Some(d.as_path()) != active).collect()
}

/// How many finished captures there are and the space they take, in bytes.
pub fn usage(root: &Path, active: Option<&Path>) -> (usize, u64) {
    let dirs = finished(root, active);
    let size = |d: &PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>();
    (dirs.len(), dirs.iter().map(size).sum())
}

/// Delete every finished capture. Gives back how many went.
pub fn clear(root: &Path, active: Option<&Path>) -> Result<usize> {
    let dirs = finished(root, active);
    for d in &dirs {
        std::fs::remove_dir_all(d)?;
    }
    Ok(dirs.len())
}

#[derive(Default)]
pub struct RawCapture {
    session: Mutex<Option<Session>>,
}

struct Session {
    dir: PathBuf,
    out: BufWriter<File>,
    t0: Instant,
    last: HashMap<String, Vec<u8>>,
    bytes: u64,
    map_saved: bool,
    full: bool,
}

impl RawCapture {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Start a new capture folder under `root`. Ends any open one.
    pub fn begin(&self, root: &Path) -> Result<PathBuf> {
        self.end();
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let mut dir = root.join(stamp.to_string());
        let mut n = 1;
        while dir.exists() {
            n += 1;
            dir = root.join(format!("{stamp}_{n}"));
        }
        std::fs::create_dir_all(&dir)?;
        let out = BufWriter::new(File::create(dir.join(FILE_NAME))?);
        *self.session.lock().unwrap_or_else(PoisonError::into_inner) = Some(Session {
            dir: dir.clone(),
            out,
            t0: Instant::now(),
            last: HashMap::new(),
            bytes: 0,
            map_saved: false,
            full: false,
        });
        tracing::info!("raw capture started: {}", dir.display());
        Ok(dir)
    }

    pub fn end(&self) {
        if let Some(mut s) = self.session.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = s.out.flush();
            tracing::info!("raw capture saved: {} ({} KB)", s.dir.display(), s.bytes / 1024);
        }
    }

    /// True while a capture is open that has no map image yet. The image is
    /// otherwise only fetched when a page asks for it, so the engine fetches
    /// it once itself and replays show the terrain.
    pub fn wants_map_image(&self) -> bool {
        self.session.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|s| !s.map_saved)
    }

    /// Folder of the capture in progress, if any.
    pub fn active_dir(&self) -> Option<PathBuf> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|s| s.dir.clone())
    }

    /// Feed one raw response. No-op when no capture is open.
    pub fn record(&self, path: &str, body: &[u8]) {
        let mut g = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(s) = g.as_mut() else { return };
        if let Err(e) = s.record(path, body) {
            tracing::warn!("raw capture write failed, stopping: {e}");
            *g = None;
        }
    }
}

impl Session {
    fn record(&mut self, path: &str, body: &[u8]) -> Result<()> {
        let endpoint = path.split('?').next().unwrap_or(path);
        if endpoint == "/map.img" {
            if !self.map_saved {
                std::fs::write(self.dir.join(MAP_IMAGE), body)?;
                self.map_saved = true;
            }
            return Ok(());
        }
        if self.full || self.last.get(endpoint).is_some_and(|b| b == body) {
            return Ok(());
        }
        self.last.insert(endpoint.to_string(), body.to_vec());
        let e = Entry {
            t: (self.t0.elapsed().as_secs_f64() * 1000.0).round() / 1000.0,
            path: path.to_string(),
            body: String::from_utf8_lossy(body).into_owned(),
        };
        let line = serde_json::to_string(&e)?;
        self.out.write_all(line.as_bytes())?;
        self.out.write_all(b"\n")?;
        // Flush per line: a crash or app restart must not lose the tail.
        self.out.flush()?;
        self.bytes += line.len() as u64 + 1;
        if self.bytes >= MAX_BYTES {
            self.full = true;
            tracing::warn!("raw capture reached {} MB, no longer recording", MAX_BYTES / 1024 / 1024);
        }
        Ok(())
    }
}

impl Drop for RawCapture {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_dedupes_and_reads_back() {
        let root = std::env::temp_dir().join(format!("wtc-capture-test-{}", std::process::id()));
        let cap = RawCapture::new();
        let dir = cap.begin(&root).unwrap();
        cap.record("/state", br#"{"valid":true,"H, m":100}"#);
        cap.record("/state", br#"{"valid":true,"H, m":100}"#); // duplicate: skipped
        cap.record("/state", br#"{"valid":true,"H, m":101}"#);
        cap.record("/hudmsg?lastEvt=0&lastDmg=0", br#"{"events":[],"damage":[]}"#);
        cap.record("/map.img", b"\x89PNG fake");
        cap.record("/gamechat?lastId=0", b"not json \xff"); // kept as-is (lossy utf-8)
        cap.end();
        cap.record("/state", b"{}"); // after end: ignored

        let entries = wt_api::capture::read(&dir).unwrap();
        let paths: Vec<_> = entries.iter().map(|e| e.endpoint()).collect();
        assert_eq!(paths, ["/state", "/state", "/hudmsg", "/gamechat"]);
        assert_eq!(entries[1].body, r#"{"valid":true,"H, m":101}"#);
        assert_eq!(entries[2].path, "/hudmsg?lastEvt=0&lastDmg=0");
        assert!(entries.windows(2).all(|w| w[0].t <= w[1].t));
        assert_eq!(std::fs::read(dir.join(MAP_IMAGE)).unwrap(), b"\x89PNG fake");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clears_only_finished_captures() {
        let root = std::env::temp_dir().join(format!("wtc-capture-clear-{}", std::process::id()));
        let cap = RawCapture::new();
        let old = cap.begin(&root).unwrap();
        cap.record("/state", b"{}");
        let running = cap.begin(&root).unwrap();
        // Something of yours in there is not the app's to delete.
        std::fs::create_dir_all(root.join("mine")).unwrap();
        std::fs::write(root.join("mine").join("notes.txt"), "keep").unwrap();
        let active = cap.active_dir();
        let (n, bytes) = usage(&root, active.as_deref());
        assert!(n == 1 && bytes > 0);
        assert_eq!(clear(&root, active.as_deref()).unwrap(), 1);
        assert!(!old.exists() && running.exists() && root.join("mine").join("notes.txt").exists());
        cap.end();
        let _ = std::fs::remove_dir_all(&root);
    }
}

//! Logging for both binaries: the console (when there is one) plus a log file
//! in the data folder, `logs\wt-companion.log`. The desktop app has no console,
//! so without the file a crash would leave no trace. Panics are logged too.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::Mutex;

use tracing_subscriber::prelude::*;
use tracing_subscriber::{fmt, EnvFilter};
use wt_core::config::app_dir;

/// Rotate to `wt-companion.old.log` past this size.
const MAX_LOG: u64 = 4 * 1024 * 1024;

pub fn log_path() -> PathBuf {
    app_dir().join("logs").join("wt-companion.log")
}

fn open_log() -> Option<File> {
    let p = log_path();
    std::fs::create_dir_all(p.parent()?).ok()?;
    if std::fs::metadata(&p).map(|m| m.len() > MAX_LOG).unwrap_or(false) {
        let _ = std::fs::rename(&p, p.with_file_name("wt-companion.old.log"));
    }
    OpenOptions::new().create(true).append(true).open(p).ok()
}

/// Install the global logger and a panic hook that writes panics to the log.
pub fn init(app: &str) {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let file = open_log().map(|f| fmt::layer().with_ansi(false).with_writer(Mutex::new(f)).with_filter(filter()));
    let _ = tracing_subscriber::registry().with(fmt::layer().with_filter(filter())).with(file).try_init();

    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let bt = std::backtrace::Backtrace::force_capture();
        tracing::error!(target: "panic", "thread '{name}' panicked: {info}\n{bt}");
        prev(info);
    }));
    tracing::info!("{app} {} starting (pid {})", env!("CARGO_PKG_VERSION"), std::process::id());
}

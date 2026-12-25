//! WT Companion core: everything that turns raw `localhost:8111` data into
//! features. The server and desktop app are thin layers over [`engine`].

pub mod brdb;
pub mod climb;
pub mod capture;
pub mod config;
pub mod engine;
pub mod flight;
pub mod guide;
pub mod history;
pub mod integrations;
pub mod killfeed;
pub mod maps;
pub mod met;
pub mod nations;
pub mod recorder;
mod repair;
pub mod replays;
pub mod route;
pub mod server_replays;
pub mod tank;
pub mod teams;
pub mod testflight;
pub mod threats;
pub mod thunderspots;
pub mod tier;
pub mod update;

pub use engine::{run, Engine, Shared};

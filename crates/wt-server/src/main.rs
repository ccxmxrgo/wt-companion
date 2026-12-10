//! Headless WT Companion: everything except the transparent overlay window.
//! Open the printed URL in a browser (or on your phone for the map/gauges).
//!
//!   wt-companion-server [--game-url http://127.0.0.1:8111] [--port 8112]

use tracing_subscriber::EnvFilter;
use wt_core::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();

    let mut cfg = Config::load_or_default();
    if let Some(u) = arg("--game-url") {
        cfg.game_url = u;
    }
    if let Some(p) = arg("--port").and_then(|p| p.parse().ok()) {
        cfg.server_port = p;
    }

    let running = wt_server::start(cfg).await?;
    println!("WT Companion dashboard: {}", running.local_url("/"));
    println!("Overlay page:           {}", running.local_url("/overlay"));
    if let Some(ip) = running.lan_ip {
        println!("On your phone:          http://{ip}:{}/map", running.port);
    }
    tokio::signal::ctrl_c().await?;
    Ok(())
}

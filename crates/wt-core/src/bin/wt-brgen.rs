//! Regenerate `crates/wt-core/data/vehicles.json` from the War Thunder datamine.
//!
//!   cargo run -p wt-core --bin wt-brgen -- <out.json>                 # download
//!   cargo run -p wt-core --bin wt-brgen -- <out.json> <wpcost> <units.csv>  # local files

use anyhow::Result;
use wt_core::brdb::BrDb;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().cloned().unwrap_or_else(|| "crates/wt-core/data/vehicles.json".into());
    let file = if args.len() >= 3 {
        let wp = std::fs::read_to_string(&args[1])?;
        let units = std::fs::read_to_string(&args[2])?;
        BrDb::from_datamine(&wp, &units, chrono::Utc::now().format("%Y-%m-%d").to_string())?
    } else {
        BrDb::download().await?
    };
    let named = file.vehicles.iter().filter(|v| !v.names.is_empty()).count();
    std::fs::write(&out, serde_json::to_string(&file)?)?;
    println!("wrote {} vehicles ({} with names) to {}", file.vehicles.len(), named, out);
    Ok(())
}

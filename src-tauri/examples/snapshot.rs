//! Reads a project's plan and its repository, and writes the snapshot the app is built with.
//!
//!     npm run snapshot -- ../cj4

use std::path::Path;

fn main() -> Result<(), String> {
    let repo = std::env::args().nth(1).ok_or("Which folder is the CJ4 repository in?")?;
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../projects/cj4");
    let plan = jobview_lib::plan::read(&here.join("plan.toml"), Path::new(&repo))?;
    let text = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
    std::fs::write(here.join("snapshot.json"), text + "\n").map_err(|e| e.to_string())?;
    println!("{}: {} parts, {} works orders, from {}", plan.name, plan.items.len(), plan.orders.len(), plan.commit);
    Ok(())
}

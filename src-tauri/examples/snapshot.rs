//! Reads a project's plan and its repository, and writes the snapshot that the tests use. With a second folder it
//! writes that list as a new JobView project too.
//!
//!     npm run snapshot -- ../cj4
//!     npm run snapshot -- ../cj4 ../my-workshop

use std::path::Path;

fn main() -> Result<(), String> {
    let mut given = std::env::args().skip(1);
    let repo = given.next().ok_or("Which folder is the CJ4 repository in?")?;
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../projects/cj4");
    let plan = jobview_lib::plan::read(&here.join("plan.toml"), Path::new(&repo))?;
    let text = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
    std::fs::write(here.join("snapshot.json"), text + "\n").map_err(|e| e.to_string())?;
    println!("{}: {} parts, {} works orders, from {}", plan.name, plan.items.len(), plan.orders.len(), plan.commit);
    if let Some(folder) = given.next() {
        jobview_lib::project::Folder(folder.clone().into()).create(&jobview_lib::import::of_plan(&plan)?)?;
        println!("A new project is in {folder}");
    }
    Ok(())
}

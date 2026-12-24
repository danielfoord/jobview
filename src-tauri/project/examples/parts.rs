//! Prints every part of a project and how far it is, its works orders, and what is wrong with the list. With a name after
//! a file, only which part that is.
//!
//! ```text
//! cargo run -p jobview-project --example parts -- FOLDER_OR_FILE [NAME]
//! ```

use jobview_project::Find;
use std::path::{Path, absolute};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = absolute(args.next().ok_or("Which folder or file?")?).map_err(|e| e.to_string())?;
    let folder = jobview_project::near(&path).ok_or("There is no project there.")?;
    let state = jobview_project::read(&folder)?;
    let how_far = |part| state.progress(part).map_or("not needed".into(), |p| p.to_string());
    if let Some(name) = args.next() {
        let part = state.part_of(Path::new(&path), &name).ok_or("No part is that.")?;
        println!("{}: {}", part.part.name, how_far(part));
        state.makers(&part.part.key).for_each(|o| println!("  {}: {:?}", o.title(), o.status));
        return Ok(());
    }
    println!("{}, in {}", state.name, state.project);
    state.parts.iter().for_each(|i| println!("  {:<12}{}", how_far(i), i.part.name));
    state.orders.iter().for_each(|o| println!("  {:<12}{}", format!("{:?}", o.status).to_lowercase(), o.title()));
    state.problems.iter().for_each(|p| println!("  problem     {}", p.text));
    Ok(())
}

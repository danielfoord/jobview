//! A JobView project, for every program that reads one: the names of things, the format of the files, and the rules
//! that say how far everything is. What the words mean is in `docs/domain-model.md`.
//!
//! ```no_run
//! let file = std::path::Path::new("/shed/door/door.step");
//! let project = jobview_project::near(file).ok_or("It belongs to no project.")?;
//! let state = jobview_project::read(&project)?;
//! if let Some(part) = state.part_of(file, "Hinge") {
//!     let is = state.progress(part).map_or("not needed".into(), |p| p.to_string());
//!     println!("{} is {is}", part.item.name);
//! }
//! # Ok::<(), String>(())
//! ```
//!
//! It only reads. Writing takes the feature `write`, which is for JobView alone.

mod boards;
mod files;
mod find;
mod rules;
mod sources;
mod state;
mod step;

pub use boards::{board_of, is_kicad};
pub use files::*;
pub use sources::{Sourcing, leads_somewhere, quoted};
pub use state::*;

use std::path::Path;

/// What the project in this folder comes to, or everything that is wrong with its files, one a line. To see whether it has
/// changed since, compare `Folder::stamp`.
pub fn read(folder: &Path) -> Result<State, String> {
    let project = Folder(folder.into()).read()?.0;
    Ok(state(&project, folder))
}

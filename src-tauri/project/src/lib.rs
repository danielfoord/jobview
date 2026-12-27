//! A JobView project on the disk, for every program that reads one: the format of its files, and what is known of the
//! design's. What the words mean and what the files come to is in `jobview-domain`, which comes with it.
//!
//! ```no_run
//! use jobview_project::Find;
//!
//! let file = std::path::Path::new("/shed/door/door.step");
//! let project = jobview_project::near(file).ok_or("It belongs to no project.")?;
//! let state = jobview_project::read(&project)?;
//! if let Some(part) = state.part_of(file, "Hinge") {
//!     let is = state.progress(part).map_or("not needed".into(), |p| p.to_string());
//!     println!("{} is {is}", part.part.name);
//! }
//! # Ok::<(), String>(())
//! ```
//!
//! It only reads. Writing takes the feature `write`, which is for JobView alone.

mod boards;
mod copies;
mod digest;
mod disk;
mod files;
mod find;
mod kicad;
mod step;

pub use boards::board_of;
pub use digest::digest_of;
pub use disk::in_design;
pub use files::*;
pub use find::Find;
pub use jobview_domain::*;
pub use step::names as names_in;

use std::path::Path;

/// What is to be soldered to a KiCad board. None if the file isn't one, or can't be read.
pub fn components_on(board: &Path) -> Option<std::sync::Arc<Vec<Component>>> {
    kicad::components(board, &version(&std::fs::metadata(board).ok()?))
}

/// What a project comes to. `folder`: where it is.
pub fn state(project: &Project, folder: &Path) -> State {
    State::of(project, &disk::look(project, folder))
}

/// What the project in this folder comes to, or everything that is wrong with its files, one a line. To see whether it has
/// changed since, compare `Folder::stamp`.
pub fn read(folder: &Path) -> Result<State, String> {
    let project = Folder(folder.into()).read()?.0;
    Ok(state(&project, folder))
}

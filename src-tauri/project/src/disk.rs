//! Looks up the files that a project names, for the domain, which has no disk.

use crate::boards::board_of;
use crate::files::{design, version};
use crate::step;
use jobview_domain::{Disk, OnDisk, Project, is_kicad};
use std::fs::{canonicalize, metadata};
use std::path::Path;

/// `folder`: where the project is.
pub fn look(p: &Project, folder: &Path) -> Disk {
    let design = design(folder);
    let inside = canonicalize(design).ok();
    let board = |file: &Path| board_of(file, inside.as_ref()?).map(|b| b.to_string_lossy().into_owned());
    let mut disk = Disk { project: folder.to_string_lossy().into_owned(), design: design.to_string_lossy().into_owned(), ..Default::default() };
    for f in p.parts.iter().flat_map(|part| &part.design_files) {
        // A link in the repository could lead out of it.
        let path = design.join(&f.file);
        if !canonicalize(&path).is_ok_and(|real| inside.as_ref().is_some_and(|i| real.starts_with(i))) {
            continue;
        }
        let Some(meta) = metadata(&path).ok().filter(|m| m.is_file()) else { continue };
        let there =
            disk.files.entry(f.file.clone()).or_insert_with(|| OnDisk { path: path.to_string_lossy().into_owned(), version: version(&meta), board: board(&path), names: None });
        // Only where somebody is looked for by name: the files can be large.
        if there.names.is_none() && !f.parts.is_empty() {
            there.names = step::names(&path, &there.version);
        }
    }
    for file in p.orders.iter().map(|o| &o.source).filter(|f| !f.is_empty()) {
        let path = design.join(file);
        if path.exists() {
            disk.order_files.insert(file.clone(), board(&path).filter(|_| is_kicad(&path)));
        }
    }
    for f in p.models.values().flatten() {
        disk.boards.extend(board(&f.path).map(|b| (f.path.clone(), b)));
    }
    disk
}

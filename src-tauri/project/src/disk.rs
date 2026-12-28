//! Looks up the files that a project names, for the domain, which has no disk.

use crate::boards::board_of;
use crate::copies::outdated;
use crate::digest::digest_of;
use crate::files::{MODELS, design, version};
use crate::{kicad, step};
use jobview_domain::{Disk, OnDisk, Project};
use std::fs::{canonicalize, metadata};
use std::path::{Path, PathBuf};

/// `folder`: where the project is.
pub fn look(p: &Project, folder: &Path) -> Disk {
    let design = design(folder);
    let inside = canonicalize(design).ok();
    let board = |file: &Path| board_of(file, inside.as_ref()?).map(|b| b.to_string_lossy().into_owned());
    let mut disk = Disk { project: folder.to_string_lossy().into_owned(), design: design.to_string_lossy().into_owned(), ..Default::default() };
    // A link in the repository could lead out of it.
    let there = |file: &str| {
        let path = design.join(file);
        let is = canonicalize(&path).is_ok_and(|real| inside.as_ref().is_some_and(|i| real.starts_with(i)));
        metadata(&path).ok().filter(|m| is && m.is_file()).map(|m| (path, m))
    };
    for f in p.designs.iter().filter_map(|d| d.revisions.last()).flat_map(|r| &r.files) {
        disk.digests.extend(there(&f.file).and_then(|(path, meta)| Some((f.file.clone(), digest_of(&path, &version(&meta))?))));
    }
    for f in p.parts.iter().flat_map(|part| &part.design_files) {
        let Some((path, meta)) = there(&f.file) else { continue };
        let there =
            disk.files.entry(f.file.clone()).or_insert_with(|| OnDisk { path: path.to_string_lossy().into_owned(), version: version(&meta), board: board(&path), names: None });
        // Only where somebody is looked for by name: the files can be large.
        if there.names.is_none() && !f.parts.is_empty() {
            there.names = step::names(&path, &there.version);
        }
        if let Some(board) = there.board.clone().filter(|b| !disk.components.contains_key(b))
            && let Ok(meta) = metadata(&board)
            && let Some(all) = kicad::components(Path::new(&board), &version(&meta))
        {
            disk.components.insert(board, all);
        }
    }
    for file in p.orders.iter().map(|o| &o.file).filter(|f| !f.is_empty()) {
        let path = design.join(file);
        if path.exists() {
            disk.order_files.insert(file.clone(), there(file).map(|(path, _)| path.to_string_lossy().into_owned()));
        }
    }
    for f in p.models.values().flatten() {
        disk.boards.extend(board(&f.path).map(|b| (f.path.clone(), b)));
    }
    let copies: Vec<_> = p.models.values().flatten().map(|f| f.path.as_path()).collect();
    let inside_it = |f: PathBuf| Some(slashes(f.strip_prefix(design).ok()?));
    disk.outdated = outdated(&copies, design, folder).into_iter().filter_map(|(copy, file)| Some((copy, inside_it(file)?))).collect();
    disk
}

/// The path of a file in the design, if it is there. `file`: its whole path, or from the design's folder. None for the
/// project's own copies, and for a link that leads out of the design.
pub fn in_design(project: &Path, file: &Path) -> Option<String> {
    let design = canonicalize(design(project)).ok()?;
    let real = canonicalize(design.join(file)).ok().filter(|f| f.is_file())?;
    if canonicalize(project.join(MODELS)).is_ok_and(|own| real.starts_with(own)) {
        return None;
    }
    // On macOS and Linux a name can have these, but a path in a project's files can't.
    Some(slashes(real.strip_prefix(design).ok()?)).filter(|f| !f.contains([':', '\\']))
}

/// As the project's files write it, on Windows too.
fn slashes(path: &Path) -> String {
    path.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/")
}

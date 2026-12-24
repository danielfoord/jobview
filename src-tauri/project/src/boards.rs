//! Which circuit board belongs to a file.

use jobview_domain::{is_kicad, is_step};
use std::path::{Path, PathBuf};

/// What BoardView can open for a file: a KiCad file itself, or the board that a STEP file was exported from. That has the
/// same name, and is in the same folder or the one above. Only what is in the folder `inside`, whose path is canonical: a
/// link could lead out of it.
pub fn board_of(file: &Path, inside: &Path) -> Option<PathBuf> {
    let there = |f: &PathBuf| std::fs::canonicalize(f).is_ok_and(|f| f.starts_with(inside) && f.is_file());
    if is_kicad(file) {
        return Some(file.to_path_buf()).filter(there);
    }
    if !is_step(file) {
        return None;
    }
    // Not `with_extension`: that would cut "lamp-1.2" short.
    let mut name = file.file_stem()?.to_os_string();
    name.push(".kicad_pcb");
    file.ancestors().skip(1).take(2).map(|folder| folder.join(&name)).find(there)
}

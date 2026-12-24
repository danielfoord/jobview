//! Which circuit board belongs to a file.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn ends_in(file: &Path, endings: &[&str]) -> bool {
    file.extension().and_then(OsStr::to_str).is_some_and(|e| endings.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A board, a schematic or a project of KiCad.
pub fn is_kicad(file: &Path) -> bool {
    ends_in(file, &["kicad_pcb", "kicad_sch", "kicad_pro"])
}

/// What BoardView can open for a file: a KiCad file itself, or the board that a STEP file was exported from. That has the
/// same name, and is in the same folder or the one above. Only what is in the folder `inside`, whose path is canonical: a
/// link could lead out of it.
pub fn board_of(file: &Path, inside: &Path) -> Option<PathBuf> {
    let there = |f: &PathBuf| std::fs::canonicalize(f).is_ok_and(|f| f.starts_with(inside) && f.is_file());
    if is_kicad(file) {
        return Some(file.to_path_buf()).filter(there);
    }
    if !ends_in(file, &["step", "stp"]) {
        return None;
    }
    // Not `with_extension`: that would cut "lamp-1.2" short.
    let mut name = file.file_stem()?.to_os_string();
    name.push(".kicad_pcb");
    file.ancestors().skip(1).take(2).map(|folder| folder.join(&name)).find(there)
}

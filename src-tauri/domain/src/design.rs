//! The design's files, and which part they show. What is on the disk is looked up by whoever has one, and told here.

use crate::Project;
use crate::component::Component;
use crate::part::Part;
use crate::values::{digest, inside};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A STEP, STL, OBJ or 3MF file of the design.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignFile {
    #[serde(deserialize_with = "inside")]
    pub file: String,
    /// Which parts of the file it is: those with this name, or whose name starts with it. Empty for all.
    #[serde(default)]
    pub parts: Vec<String>,
}

/// A file in `models`. One that is only to be added is still where the user has it.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    pub name: String,
    pub path: PathBuf,
    /// Other when the file has changed.
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelView {
    /// Of a file in the project.
    pub id: Option<i64>,
    /// The file's name, or its path in the design.
    pub name: String,
    pub parts: Vec<String>,
    /// None if it isn't there.
    pub path: Option<String>,
    /// Other when the file has changed.
    pub version: String,
    /// The KiCad file to open for it in BoardView: itself, or the board that a STEP file was exported from.
    pub board: Option<String>,
    /// It is a KiCad file, so there is no shape to show.
    pub flat: bool,
    /// It is what the part is printed from.
    pub print: bool,
}

/// What is known of the files that a project names.
#[derive(Debug, Default)]
pub struct Disk {
    /// The project's folder.
    pub project: String,
    /// Where the design's files are named from.
    pub design: String,
    /// The files of parts, by their paths in the design. One that isn't there is left out.
    pub files: HashMap<String, OnDisk>,
    /// The files of works orders that are there, by their paths in the design, with the whole path. None instead of that for
    /// one that isn't really in the design, or is a folder.
    pub order_files: HashMap<String, Option<String>>,
    /// The board that belongs to a model in the project, by the whole path of the model.
    pub boards: HashMap<PathBuf, String>,
    /// Models in the project of which the design has a file with the same name and other contents: the whole path of the
    /// model, and the path in the design.
    pub outdated: HashMap<PathBuf, String>,
    /// What is soldered to the design's circuit boards, by the whole path of the board.
    pub components: HashMap<String, Arc<Vec<Component>>>,
    /// Of the files in the newest revision of each design, by their paths in the design. One that isn't there is left out.
    pub digests: HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct OnDisk {
    pub path: String,
    /// Other when the file has changed.
    pub version: String,
    pub board: Option<String>,
    /// What the things in it are called, if that was looked up.
    pub names: Option<Arc<Vec<String>>>,
}

fn ends_in(file: &Path, endings: &[&str]) -> bool {
    file.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A board, a schematic or a project of KiCad.
pub fn is_kicad(file: &Path) -> bool {
    ends_in(file, &["kicad_pcb", "kicad_sch", "kicad_pro"])
}

pub fn is_step(file: &Path) -> bool {
    ends_in(file, &["step", "stp"])
}

/// A STEP, STL, OBJ or 3MF file, by its name: what JobView shows, and StepView's loader reads.
pub fn is_model(file: &Path) -> bool {
    is_step(file) || ends_in(file, &["stl", "obj", "3mf"])
}

/// A file for the slicer. It could read a STEP file too, but that is only what the print file is made from.
pub fn is_print(file: &Path) -> bool {
    ends_in(file, &["3mf", "stl"])
}

/// The project's own first, then those of the design. The part itself is left without them.
pub(crate) fn models_of(part: &mut Part, project: &Project, disk: &Disk) -> Vec<ModelView> {
    let own = project.models.get(&part.key).into_iter().flatten().map(|f| ModelView {
        id: Some(digest(&format!("model {} {} {}", part.key, f.name, f.version))),
        name: f.name.clone(),
        path: Some(f.path.to_string_lossy().into_owned()),
        version: f.version.clone(),
        board: disk.boards.get(&f.path).cloned(),
        ..Default::default()
    });
    let of_design = std::mem::take(&mut part.design_files).into_iter().map(|m| {
        let there = disk.files.get(&m.file).cloned();
        let (path, OnDisk { version, board, .. }) = (there.as_ref().map(|f| f.path.clone()), there.unwrap_or_default());
        ModelView { path, version, board, parts: m.parts, name: m.file, ..Default::default() }
    });
    own.chain(of_design).map(|m| ModelView { flat: is_kicad(Path::new(&m.name)), print: part.made && is_print(Path::new(&m.name)), ..m }).collect()
}

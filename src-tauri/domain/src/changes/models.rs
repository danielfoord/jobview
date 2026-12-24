//! The model files of a part: copies in the project, and links to the design's.

use super::meant::part_mut;
use super::{Res, World};
use crate::Project;
use crate::design::{DesignFile, ModelFile, ModelView, is_kicad, is_model};
use crate::part::PartView;
use serde::Deserialize;
use std::path::Path;

/// The id of a file in the project, or the path of one of the design's.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ModelRef {
    Id(i64),
    Name(String),
}

/// Gives a part a file. One of the design's is linked, so that it is always as the design has it. Any other is copied when
/// the project is written. `names`: which parts of the design's file it is, all if left out. Says what it did.
pub(crate) fn add_model(p: &mut Project, i: &PartView, path: &str, names: Option<Vec<String>>, world: &impl World) -> Res<String> {
    put_model(p, i, path, names, None, world)
}

/// Another file in place of one. It stays in its place among the design's, and for the same file the names stay too.
pub(crate) fn replace_model(p: &mut Project, i: &PartView, which: Option<ModelRef>, path: &str, names: Option<Vec<String>>, world: &impl World) -> Res<String> {
    let (old, link) = drop_model(p, i, which)?;
    let (at, was) = link.map_or((None, None), |(at, file)| (Some(at), Some(file)));
    let names = names.or_else(|| was.filter(|f| world.in_design(Path::new(path)).as_ref() == Some(&f.file)).map(|f| f.parts));
    Ok(format!("{old} replaced: {}", put_model(p, i, path, names, at, world)?))
}

/// `at`: its place among the design's files, if it isn't to be the last.
fn put_model(p: &mut Project, i: &PartView, path: &str, names: Option<Vec<String>>, at: Option<usize>, world: &impl World) -> Res<String> {
    let from = Path::new(path);
    let names: Vec<String> = names.unwrap_or_default().iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    let Some(name) = from.file_name().map(|n| n.to_string_lossy().into_owned()) else { return Err("That isn't a file.".into()) };
    if let Some(file) = world.in_design(from) {
        if !is_model(from) && !is_kicad(from) {
            return Err("Only STEP, STL, OBJ, 3MF and KiCad files can be linked.".into());
        }
        let files = &mut part_mut(p, &i.part.key)?.design_files;
        if files.iter().any(|f| f.file == file) {
            return Err(format!("{} is linked to {file} already.", i.part.name));
        }
        let shows = if names.is_empty() { String::new() } else { format!(", as {}", names.join(", ")) };
        let says = format!("linked to {file} of the design{shows}");
        files.insert(at.unwrap_or(files.len()).min(files.len()), DesignFile { file, parts: names });
        return Ok(says);
    }
    if !from.is_absolute() {
        return Err(format!("The design has no file {path}. Give its path from the design's folder, or the whole path from the root of the disk."));
    }
    if !is_model(from) || name.starts_with('.') {
        return Err("Only STEP, STL, OBJ and 3MF files can be shown.".into());
    }
    // Now, so that a preview finds out too.
    let version = world.version_of(from)?;
    if !names.is_empty() {
        return Err(format!("{path} isn't a file of the design, so it is copied and shown whole. Leave out the names."));
    }
    let files = p.models.entry(i.part.key.clone()).or_default();
    if files.iter().any(|f| f.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} has a model file {name} already. Replace that one, or give this one another name.", i.part.name));
    }
    files.push(ModelFile { name: name.clone(), path: from.into(), version });
    Ok(format!("{name} copied into the project"))
}

/// Takes a model off a part, whether it is in the project or the design. Gives its name, and for one of the
/// design's its place among them.
pub(crate) fn drop_model(p: &mut Project, i: &PartView, which: Option<ModelRef>) -> Res<(String, Option<(usize, DesignFile)>)> {
    let name = &i.part.name;
    let at = match (which, &i.models[..]) {
        (_, []) => return Err(format!("{name} has no model file.")),
        (None, [_]) => 0,
        (None, all) => return Err(format!("Which model file of {name}: {}?", all.iter().map(called).collect::<Vec<_>>().join("; "))),
        (Some(ModelRef::Id(id)), all) => all.iter().position(|m| m.id == Some(id)).ok_or_else(|| format!("{name} has no model file with the id {id}."))?,
        (Some(ModelRef::Name(n)), all) => all.iter().position(|m| m.name == n).ok_or_else(|| format!("{name} has no model file {n}."))?,
    };
    let m = &i.models[at];
    if m.id.is_some() {
        if let Some(files) = p.models.get_mut(&i.part.key) {
            files.retain(|f| f.name != m.name);
        }
        return Ok((m.name.clone(), None));
    }
    let files = &mut part_mut(p, &i.part.key)?.design_files;
    let link = files.iter().position(|f| f.file == m.name && f.parts == m.parts).map(|at| (at, files.remove(at)));
    Ok((m.name.clone(), link))
}

fn called(m: &ModelView) -> String {
    m.id.map_or_else(|| m.name.clone(), |id| format!("{id} ({})", m.name))
}

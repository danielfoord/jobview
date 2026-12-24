//! The model files of a part: copies in the project, and references to the design's.

use super::meant::part_mut;
use super::{Res, World};
use crate::Project;
use crate::design::{ModelFile, ModelView, is_model};
use crate::part::ItemView;
use serde::Deserialize;
use std::path::Path;

/// The id of a file in the project, or the path of one of the design's.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ModelRef {
    Id(i64),
    Name(String),
}

/// Takes on a file for a part. It is copied when the project is written. Gives its name.
pub(crate) fn add_model(p: &mut Project, i: &ItemView, path: &str, world: &impl World) -> Res<String> {
    let from = Path::new(path);
    let Some(name) = from.file_name().map(|n| n.to_string_lossy().into_owned()) else { return Err("That isn't a file.".into()) };
    if !from.is_absolute() {
        return Err(format!("Give the whole path of {path}, from the root of the disk."));
    }
    if !is_model(from) || name.starts_with('.') {
        return Err("Only STEP, STL, OBJ and 3MF files can be shown.".into());
    }
    // Now, so that a preview finds out too.
    let version = world.version_of(from)?;
    let files = p.models.entry(i.item.key.clone()).or_default();
    if files.iter().any(|f| f.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} has a model file {name} already. Replace that one, or give this one another name.", i.item.name));
    }
    files.push(ModelFile { name: name.clone(), path: from.into(), version });
    Ok(name)
}

/// Takes a model off a part, whether it is in the project or the design. Gives its name.
pub(crate) fn drop_model(p: &mut Project, i: &ItemView, which: Option<ModelRef>) -> Res<String> {
    let name = &i.item.name;
    let at = match (which, &i.models[..]) {
        (_, []) => return Err(format!("{name} has no model file.")),
        (None, [_]) => 0,
        (None, all) => return Err(format!("Which model file of {name}: {}?", all.iter().map(called).collect::<Vec<_>>().join("; "))),
        (Some(ModelRef::Id(id)), all) => all.iter().position(|m| m.id == Some(id)).ok_or_else(|| format!("{name} has no model file with the id {id}."))?,
        (Some(ModelRef::Name(n)), all) => all.iter().position(|m| m.name == n).ok_or_else(|| format!("{name} has no model file {n}."))?,
    };
    let m = &i.models[at];
    if m.id.is_some() {
        if let Some(files) = p.models.get_mut(&i.item.key) {
            files.retain(|f| f.name != m.name);
        }
    } else {
        part_mut(p, &i.item.key)?.design_files.retain(|x| x.file != m.name || x.parts != m.parts);
    }
    Ok(m.name.clone())
}

fn called(m: &ModelView) -> String {
    m.id.map_or_else(|| m.name.clone(), |id| format!("{id} ({})", m.name))
}

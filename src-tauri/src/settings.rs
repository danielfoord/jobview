//! What is of this computer and not of a project: `settings.json`, in the folder with the app's data.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The project that was open last.
    pub project: Option<PathBuf>,
    /// Where the design's repository is, by the folder of the project.
    pub designs: BTreeMap<String, String>,
}

fn name(project: &Path) -> String {
    std::fs::canonicalize(project).unwrap_or_else(|_| project.into()).to_string_lossy().into_owned()
}

impl Settings {
    /// Without a file, or with one that can't be read, nothing is set.
    pub fn read(data: &Path) -> Self {
        std::fs::read(data.join("settings.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    pub fn change(data: &Path, change: impl FnOnce(&mut Self)) -> Result<(), String> {
        let mut settings = Self::read(data);
        change(&mut settings);
        let (file, new) = (data.join("settings.json"), data.join("settings.json.new"));
        let write = || {
            std::fs::create_dir_all(data)?;
            std::fs::write(&new, serde_json::to_vec_pretty(&settings)?)?;
            std::fs::rename(&new, &file)
        };
        write().map_err(|e: std::io::Error| format!("Can't write {}: {e}", file.display()))
    }

    pub fn design(&self, project: &Path) -> Option<String> {
        self.designs.get(&name(project)).cloned()
    }

    pub fn set_design(&mut self, project: &Path, design: &str) {
        self.designs.insert(name(project), design.into());
    }
}

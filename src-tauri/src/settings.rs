//! What is of this computer and not of a project: `settings.json`, in the folder with the app's data.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The project that was open last.
    pub project: Option<PathBuf>,
    /// Those that were open, the newest first.
    pub recent: Vec<Recent>,
}

/// For the start screen.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub path: PathBuf,
    /// Empty if it isn't known.
    pub name: String,
    /// In seconds since 1970.
    pub opened: Option<i64>,
}

const MOST: usize = 6;

/// Two ways to write one folder count as the same, for as long as it is there.
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    a == b || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b))
}

impl Settings {
    /// Notes that this project was opened just now.
    pub fn open(&mut self, path: PathBuf, name: String) {
        // One from before there was this list.
        if let Some(last) = self.project.take().filter(|p| !self.recent.iter().any(|r| same(&r.path, p))) {
            self.recent.insert(0, Recent { path: last, ..Recent::default() });
        }
        self.recent.retain(|r| !same(&r.path, &path));
        self.recent.insert(0, Recent { path: path.clone(), name, opened: Some(chrono::Utc::now().timestamp()) });
        self.recent.truncate(MOST);
        self.project = Some(path);
    }

    /// Empties the list. The projects stay.
    pub fn forget(&mut self) {
        (self.project, self.recent) = (None, vec![]);
    }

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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jobview-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn paths(s: &Settings) -> Vec<&Path> {
        s.recent.iter().map(|r| r.path.as_path()).collect()
    }

    #[test]
    fn recent_projects_are_kept_the_newest_first_and_each_once() {
        let data = folder("recent");
        let (shed, desk) = (data.join("garden shed ü"), data.join("desk"));
        std::fs::create_dir_all(&shed).unwrap();
        std::fs::create_dir_all(&desk).unwrap();
        for (path, name) in [(&shed, "Shed"), (&desk, "Desk"), (&desk.join("..").join("garden shed ü"), "Garden shed")] {
            Settings::change(&data, |s| s.open(path.clone(), name.into())).unwrap();
        }
        let now = Settings::read(&data);
        assert_eq!(now.recent.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Garden shed", "Desk"], "one folder, written in two ways");
        assert!(now.recent.iter().all(|r| r.opened.is_some()));
        assert_eq!(now.project.as_ref(), Some(&now.recent[0].path));
        // One that is gone stays on the list: its disk may only be away.
        std::fs::remove_dir_all(&desk).unwrap();
        Settings::change(&data, |s| (0..9).for_each(|n| s.open(data.join(n.to_string()), String::new()))).unwrap();
        let now = Settings::read(&data);
        assert_eq!(paths(&now), [8, 7, 6, 5, 4, 3].map(|n| data.join(n.to_string())), "no more than {MOST}");
        Settings::change(&data, Settings::forget).unwrap();
        assert_eq!(Settings::read(&data), Settings::default());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn the_last_project_of_an_older_jobview_is_on_the_list_once_another_is_opened() {
        let data = folder("older");
        std::fs::write(data.join("settings.json"), r#"{ "project": "/made/up/shed" }"#).unwrap();
        assert_eq!(Settings::read(&data).recent, []);
        Settings::change(&data, |s| s.open("/made/up/desk".into(), "Desk".into())).unwrap();
        let now = Settings::read(&data);
        assert_eq!(paths(&now), [Path::new("/made/up/desk"), Path::new("/made/up/shed")]);
        assert_eq!(now.recent[1], Recent { path: "/made/up/shed".into(), ..Recent::default() });
        std::fs::remove_dir_all(&data).unwrap();
    }
}

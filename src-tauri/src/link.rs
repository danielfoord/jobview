//! What another app asks to be shown: a part or a works order of a project. Asked for with a link:
//! `jobview://open?project=/path/workshop&part=mouse` or `…&order=WO-012`. A link only shows. It changes nothing in a
//! project, and the page asks before it leaves the one that is open.

use crate::project::Folder;
use crate::settings::same;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Url;

#[derive(Debug, PartialEq, Serialize)]
pub struct Link {
    /// Its folder.
    pub project: PathBuf,
    pub name: String,
    /// It is the one that is open.
    pub open: bool,
    /// Their keys. Whether they are there, the page finds out. At most one of the two.
    pub part: Option<String>,
    pub order: Option<String>,
}

/// `now`: the project that is open.
pub fn read(url: &Url, now: Option<&Path>) -> Result<Link, String> {
    if url.scheme() != "jobview" || url.host_str() != Some("open") {
        return Err("JobView doesn't know such a link.".into());
    }
    let given = |name: &str| url.query_pairs().find(|(k, v)| k == name && !v.trim().is_empty()).map(|(_, v)| v.into_owned());
    let project = given("project").map(PathBuf::from).ok_or("The link doesn't say which project to open.")?;
    // There is no folder that a shorter path could start from.
    if !project.is_absolute() {
        return Err(format!("The link needs the full path of a project, not {}.", project.display()));
    }
    let folder = Folder(project);
    if !folder.is_project() {
        return Err(format!("The link is to a folder that isn't a JobView project: {}", folder.0.display()));
    }
    let (part, order) = (given("part"), given("order"));
    if part.is_some() && order.is_some() {
        return Err("The link names both a part and a works order. It can only be one.".into());
    }
    let name = folder.read().map_err(|e| format!("The project of the link can't be read: {e}"))?.0.about.name;
    Ok(Link { open: now.is_some_and(|now| same(now, &folder.0)), name, project: folder.0, part, order })
}

/// The last link that came, until the page takes it. That may still be loading.
#[derive(Default)]
pub struct Asked(Mutex<Option<Url>>);

impl Asked {
    pub fn take(&self) -> Option<Url> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// Links come from the system on macOS only.
#[cfg(target_os = "macos")]
pub fn opened(app: &tauri::AppHandle, urls: &[Url]) {
    use tauri::{Emitter, Manager};
    let Some(last) = urls.last() else { return };
    *app.state::<Asked>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(last.clone());
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit("link", ());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::{folder, observatory};

    fn link(project: &Path, more: &str) -> Url {
        let mut url = Url::parse("jobview://open").unwrap();
        url.query_pairs_mut().append_pair("project", &project.to_string_lossy());
        Url::parse(&format!("{url}{more}")).unwrap()
    }

    #[test]
    fn a_link_names_a_project_and_a_part_or_an_order() {
        let s = observatory();
        let found = read(&link(s.path(), "&part=M3%20%C3%97%2010%20mm%20cap%20screw"), None).unwrap();
        let name = s.state().unwrap().name;
        assert_eq!(found, Link { project: s.path().into(), name, open: false, part: Some("M3 × 10 mm cap screw".into()), order: None });
        let found = read(&link(s.path(), "&order=WO-012&part="), Some(&s.path().join("orders/.."))).unwrap();
        assert_eq!((found.open, found.part, found.order.as_deref()), (true, None, Some("WO-012")));
        assert!(read(&link(s.path(), ""), None).is_ok(), "just the project");
        assert!(read(&link(s.path(), "&part=mouse&order=WO-001"), None).unwrap_err().contains("only be one"));
    }

    #[test]
    fn other_links_open_nothing() {
        let s = observatory();
        let dir = folder("link");
        for (url, why) in [
            (link(&dir, ""), "isn't a JobView project"),
            (link(&s.path().join("parts.toml"), ""), "isn't a JobView project"),
            (link(Path::new("workshop"), ""), "full path"),
            (Url::parse("jobview://open").unwrap(), "which project"),
            (Url::parse(&link(s.path(), "").as_str().replace("//open", "//delete")).unwrap(), "such a link"),
            (Url::parse(&link(s.path(), "").as_str().replace("jobview:", "stepview:")).unwrap(), "such a link"),
        ] {
            assert!(read(&url, None).unwrap_err().contains(why), "{url}");
        }
        std::fs::write(s.path().join("parts.toml"), "[[parts]").unwrap();
        assert!(read(&link(s.path(), ""), None).unwrap_err().contains("parts.toml, line 1"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

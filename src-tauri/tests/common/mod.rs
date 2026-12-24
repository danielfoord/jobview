//! A made-up list as a project in a folder of its own, which is gone at the end of a test.
#![allow(dead_code)]

use jobview_lib::project::{Folder, Project};
use jobview_lib::project::{ItemView, State};
use jobview_lib::store::Store;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Kept(pub Store, pub PathBuf);

impl std::ops::Deref for Kept {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.0
    }
}

impl std::ops::DerefMut for Kept {
    fn deref_mut(&mut self) -> &mut Store {
        &mut self.0
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

pub fn project() -> Project {
    Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/observatory")).read().unwrap().0
}

pub fn store(project: &Project) -> Kept {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("jobview-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Kept(Store::create(&dir.join("project"), &dir.join("data"), project).unwrap(), dir)
}

/// The number of a works order, by its name.
pub fn wo(name: &str) -> String {
    project().orders.iter().find(|o| o.name == name).unwrap_or_else(|| panic!("no {name}")).key.clone()
}

pub fn item<'a>(s: &'a State, key: &str) -> &'a ItemView {
    s.items.iter().find(|i| i.item.key == key).unwrap_or_else(|| panic!("no {key}"))
}

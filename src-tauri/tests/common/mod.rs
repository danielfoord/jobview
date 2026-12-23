//! The CJ4 list as a project in a folder of its own, which is gone at the end of a test.
#![allow(dead_code)]

use jobview_lib::import::of_plan;
use jobview_lib::plan::Snapshot;
use jobview_lib::store::{ItemView, State, Store};
use std::path::PathBuf;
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

pub fn project() -> Snapshot {
    serde_json::from_str(include_str!("../../../projects/cj4/snapshot.json")).unwrap()
}

pub fn store(plan: &Snapshot) -> Kept {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("jobview-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    Kept(Store::create(&dir.join("project"), &dir.join("data"), &of_plan(plan).unwrap()).unwrap(), dir)
}

/// The number of a works order of the plan.
pub fn wo(key: &str) -> String {
    let n = project().orders.iter().position(|o| o.key == key).unwrap_or_else(|| panic!("no {key}"));
    format!("WO-{:03}", n + 1)
}

pub fn item<'a>(s: &'a State, key: &str) -> &'a ItemView {
    s.items.iter().find(|i| i.item.key == key).unwrap_or_else(|| panic!("no {key}"))
}

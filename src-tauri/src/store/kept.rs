//! The models of the last two revisions of each design, so that they can be looked at side by side once the files have
//! changed. They are kept with what is of this computer: in the project they would only make it large.

use crate::project::{Kept, ModelView, Project, digest, digest_of, is_model, version};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;

pub struct Earlier(PathBuf);

fn name(f: &Kept) -> String {
    format!("{}.{}", f.digest, Path::new(&f.file).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase())
}

fn is_it(path: &Path, f: &Kept) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && digest_of(path, &version(&m)).as_ref() == Some(&f.digest))
}

impl Earlier {
    pub fn of(data: &Path, project: &Path) -> Self {
        let project = fs::canonicalize(project).unwrap_or_else(|_| project.into());
        Self(data.join("revisions").join(digest(&project.to_string_lossy()).to_string()))
    }

    /// Copies the models of a new revision, and drops those that are too old. `design`: where its files are.
    pub fn keep(&self, was: &Project, now: &Project, design: &Path) -> Res<()> {
        let last = |p: &Project| p.designs.iter().map(|d| (d.part.clone(), d.revisions.len())).collect::<HashSet<_>>();
        if last(was) == last(now) {
            return Ok(());
        }
        let models = |n: usize| now.designs.iter().flat_map(move |d| d.revisions.iter().rev().take(n)).flat_map(|r| &r.files).filter(|f| is_model(Path::new(&f.file)));
        for f in models(1) {
            let (from, to) = (design.join(&f.file), self.0.join(name(f)));
            // That of another design may have changed since.
            if to.exists() || !is_it(&from, f) {
                continue;
            }
            let failed = |e: std::io::Error| format!("Can't keep a copy of {}: {e}", f.file);
            fs::create_dir_all(&self.0).map_err(failed)?;
            let new = to.with_extension("new");
            fs::copy(&from, &new).and_then(|_| fs::rename(&new, &to)).map_err(failed)?;
        }
        let wanted: HashSet<_> = models(2).map(name).collect();
        for old in fs::read_dir(&self.0).into_iter().flatten().flatten().filter(|e| !wanted.contains(&*e.file_name().to_string_lossy())) {
            let _ = fs::remove_file(old.path());
        }
        Ok(())
    }

    /// A file as it was in a revision: the design's, if that hasn't changed, or else the copy.
    pub fn find(&self, f: &Kept, design: &Path) -> Res<ModelView> {
        let path = [design.join(&f.file), self.0.join(name(f))].into_iter().find(|p| is_it(p, f));
        let path = path.ok_or_else(|| format!("{} has changed since, and this computer has no copy of it as it was.", f.file))?;
        Ok(ModelView { name: f.file.clone(), path: Some(path.to_string_lossy().into_owned()), version: f.digest.clone(), ..Default::default() })
    }
}

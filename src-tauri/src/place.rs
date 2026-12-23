//! Where a backup is kept: a folder, or Google Drive (google.rs). Files go by their path in it, with `/`.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub type Res<T> = Result<T, String>;

pub trait Place {
    /// Every file, with its size.
    fn files(&self) -> Res<HashMap<String, u64>>;
    fn fetch(&self, name: &str, to: &Path) -> Res<()>;
    /// Replaces the one that is there, all at once.
    fn store(&self, from: &Path, name: &str) -> Res<()>;
    fn rename(&self, from: &str, to: &str) -> Res<()>;
    fn remove(&self, name: &str) -> Res<()>;
}

impl<P: Place> Place for &P {
    fn files(&self) -> Res<HashMap<String, u64>> {
        (**self).files()
    }
    fn fetch(&self, name: &str, to: &Path) -> Res<()> {
        (**self).fetch(name, to)
    }
    fn store(&self, from: &Path, name: &str) -> Res<()> {
        (**self).store(from, name)
    }
    fn rename(&self, from: &str, to: &str) -> Res<()> {
        (**self).rename(from, to)
    }
    fn remove(&self, name: &str) -> Res<()> {
        (**self).remove(name)
    }
}

pub fn io(what: &Path) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", what.display())
}

pub struct Folder(pub PathBuf);

impl Folder {
    fn walk(&self, dir: &Path, files: &mut HashMap<String, u64>) -> Res<()> {
        for entry in fs::read_dir(dir).map_err(io(dir))? {
            let path = entry.map_err(io(dir))?.path();
            let meta = fs::metadata(&path).map_err(io(&path))?;
            if meta.is_dir() {
                self.walk(&path, files)?;
                continue;
            }
            let name = path.strip_prefix(&self.0).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            // iCloud used to leave `.name.icloud` for a file that is only on the server.
            if name.ends_with(".icloud") {
                return Err("The backup is still being downloaded from iCloud.".into());
            }
            files.insert(name, meta.len());
        }
        Ok(())
    }

    fn at(&self, name: &str) -> Res<PathBuf> {
        let path = self.0.join(name);
        let dir = path.parent().unwrap_or(&self.0);
        fs::create_dir_all(dir).map_err(io(dir))?;
        Ok(path)
    }
}

impl Place for Folder {
    fn files(&self) -> Res<HashMap<String, u64>> {
        if !self.0.parent().is_some_and(Path::is_dir) {
            return Err(format!("{} isn't there. Is the disk connected?", self.0.display()));
        }
        let mut files = HashMap::new();
        if self.0.is_dir() {
            self.walk(&self.0, &mut files)?;
        }
        Ok(files)
    }

    fn fetch(&self, name: &str, to: &Path) -> Res<()> {
        let from = self.0.join(name);
        fs::copy(&from, to).map(|_| ()).map_err(io(&from))
    }

    fn store(&self, from: &Path, name: &str) -> Res<()> {
        let to = self.at(name)?;
        let part = to.with_extension("part");
        fs::copy(from, &part).map_err(io(&to))?;
        File::options().write(true).open(&part).and_then(|f| f.sync_all()).map_err(io(&to))?;
        fs::rename(&part, &to).map_err(io(&to))
    }

    fn rename(&self, from: &str, to: &str) -> Res<()> {
        let (from, to) = (self.0.join(from), self.at(to)?);
        fs::rename(&from, to).map_err(io(&from))
    }

    fn remove(&self, name: &str) -> Res<()> {
        let file = self.0.join(name);
        fs::remove_file(&file).map_err(io(&file))
    }
}

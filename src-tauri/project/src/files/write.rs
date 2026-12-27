//! Writing a project. Only with the feature `write`, which nobody but JobView switches on: it is the one that writes.

use super::*;
use jobview_domain::POUNDS;
use std::io::Write as _;
use std::time::{Duration, Instant};

const HEADER: &str = "# JobView writes this file, and you can edit it too. Lines like this one aren't kept.\n\n";

/// The same text for the same content. What says nothing is left out.
fn text_of<T: Serialize>(what: &T) -> Res<String> {
    fn tidy(table: toml::Table) -> toml::Table {
        table.into_iter().filter_map(|(k, v)| Some((k.clone(), value(&k, v)?))).collect()
    }
    fn number(v: toml::Value) -> toml::Value {
        match v {
            toml::Value::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => toml::Value::Integer(f as i64),
            v => v,
        }
    }
    fn value(key: &str, v: toml::Value) -> Option<toml::Value> {
        use toml::Value as V;
        match v {
            // Worked out when it is read.
            _ if key == "id" => None,
            // By part, whose key can be anything.
            V::Table(t) if matches!(key, "parts" | "needs") => (!t.is_empty()).then(|| V::Table(t.into_iter().map(|(k, v)| (k, number(v))).collect())),
            V::Table(t) => Some(V::Table(tidy(t))),
            V::Array(a) => (!a.is_empty()).then(|| V::Array(a.into_iter().map(|v| if let V::Table(t) = v { V::Table(tidy(t)) } else { v }).collect())),
            V::String(s) => (!s.is_empty() && !(key == "currency" && s == POUNDS)).then_some(V::String(s)),
            V::Boolean(b) => b.then_some(v),
            V::Float(1.0) if matches!(key, "pack" | "quantity") => None,
            v => Some(number(v)),
        }
    }
    let table = toml::Table::try_from(what).map_err(|e| e.to_string())?;
    Ok(format!("{HEADER}{}", toml::to_string_pretty(&tidy(table)).map_err(|e| e.to_string())?))
}
/// What to write, by paths in the folder.
type Files = Vec<(String, Content)>;

enum Content {
    Text(String),
    CopyOf(PathBuf),
}

fn failed(what: &str, path: &Path, e: &std::io::Error) -> String {
    format!("Can't {what} {}: {e}", path.display())
}

impl Folder {
    /// What has to be written and then what has to go, to get from one to the other. In such an order that whatever
    /// is there, if the computer stops half-way, can be read.
    fn changes(before: &Project, after: &Project) -> Res<(Files, Vec<String>)> {
        fn text<T: Serialize + DeserializeOwned + PartialEq>(name: &str, what: &T) -> Res<(String, Content)> {
            let text = text_of(what)?;
            // Nothing is written that couldn't be read again.
            if parse::<T>(name, &text)? != *what {
                return Err(format!("{name} can't be written so that it reads the same."));
            }
            Ok((name.into(), Content::Text(text)))
        }
        let (mut put, mut drop) = (vec![], vec![]);
        let model = |part: &str, name: &str| format!("{MODELS}/{part}/{name}");
        for (part, files) in &after.models {
            let old = before.models.get(part).map_or(&[][..], |f| f);
            put.extend(files.iter().filter(|f| !old.contains(f)).map(|f| (model(part, &f.name), Content::CopyOf(f.path.clone()))));
        }
        // An older JobView can go on opening the project until something in it is new to that one.
        let format = match () {
            () if after.designs.iter().flat_map(|d| &d.revisions).any(|r| r.trial.is_some()) => FORMAT,
            () if after.about.printer.is_some() || after.designs.iter().flat_map(|d| &d.revisions).any(|r| !r.checks.is_empty()) => 5,
            () if !after.designs.is_empty() => 4,
            () if after.parts.iter().any(|p| !p.fits.is_empty()) => 3,
            () if after.orders.iter().any(|o| o.kind.is_some()) || after.parts.iter().any(|p| p.bare_board || !p.material.is_empty()) => 2,
            () => 1,
        };
        let about = About { format: after.about.format.max(format), ..after.about.clone() };
        if before.about != about {
            put.push(text(MAIN, &about)?);
        }
        if before.parts != after.parts {
            let parts = Parts { parts: after.parts.clone() };
            let (name, content) = (PARTS, text_of(&parts)?);
            if parse::<Parts>(name, &content)?.parts != parts.parts {
                return Err(format!("{name} can't be written so that it reads the same."));
            }
            put.push((name.into(), Content::Text(content)));
        }
        for o in after.orders.iter().filter(|o| !before.orders.contains(o)) {
            let name = format!("{ORDERS}/{}.toml", o.key);
            let mut content = toml::Table::try_from(o).map_err(|e| e.to_string())?;
            content.remove("key");
            let content = text_of(&content)?;
            if (Order { key: o.key.clone(), ..parse(&name, &content)? }) != *o {
                return Err(format!("{name} can't be written so that it reads the same."));
            }
            put.push((name, Content::Text(content)));
        }
        for d in after.designs.iter().filter(|d| !before.designs.contains(d)) {
            let name = format!("{DESIGNS}/{}.toml", d.part);
            let mut content = toml::Table::try_from(d).map_err(|e| e.to_string())?;
            content.remove("part");
            let content = text_of(&content)?;
            if (Design { part: d.part.clone(), ..parse(&name, &content)? }) != *d {
                return Err(format!("{name} can't be written so that it reads the same."));
            }
            put.push((name, Content::Text(content)));
        }
        if before.purchases != after.purchases {
            let bought = Purchases { purchases: after.purchases.clone() };
            let content = text_of(&bought)?;
            if parse::<Purchases>(PURCHASES, &content)?.purchases != bought.purchases {
                return Err(format!("{PURCHASES} can't be written so that it reads the same."));
            }
            put.push((PURCHASES.into(), Content::Text(content)));
        }
        drop.extend(before.orders.iter().filter(|o| !after.orders.iter().any(|x| x.key == o.key)).map(|o| format!("{ORDERS}/{}.toml", o.key)));
        drop.extend(before.designs.iter().filter(|d| !after.designs.iter().any(|x| x.part == d.part)).map(|d| format!("{DESIGNS}/{}.toml", d.part)));
        for (part, files) in &before.models {
            let new = after.models.get(part).map_or(&[][..], |f| f);
            drop.extend(files.iter().filter(|f| !new.iter().any(|x| x.name == f.name)).map(|f| model(part, &f.name)));
        }
        Ok((put, drop))
    }

    /// Writes the files that differ, each at once. `texts`: as they were when `before` was read.
    pub fn write(&self, before: &Project, after: &Project, texts: &Texts) -> Res<()> {
        let (put, drop) = Self::changes(before, after)?;
        self.carry_out(put, drop, texts, usize::MAX)
    }

    /// For a test, as if the computer stopped after so many files. Says whether that was all of them.
    #[doc(hidden)]
    pub fn write_some(&self, before: &Project, after: &Project, texts: &Texts, most: usize) -> Res<bool> {
        let (put, drop) = Self::changes(before, after)?;
        let all = put.len() + drop.len() <= most;
        self.carry_out(put, drop, texts, most).map(|()| all)
    }

    /// `most`: so many files, for a test of what is there if it stops half-way.
    fn carry_out(&self, put: Files, drop: Vec<String>, texts: &Texts, most: usize) -> Res<()> {
        // An editor takes no notice of the lock.
        for name in put.iter().filter(|(_, c)| matches!(c, Content::Text(_))).map(|(n, _)| n).chain(drop.iter().filter(|n| n.ends_with(".toml"))) {
            if self.text(name, &mut Texts::new())?.as_ref() != texts.get(name) {
                return Err(format!("{name} was changed by another program just now. Nothing was written: try again."));
            }
        }
        let mut ready = Vec::new();
        let made = put.into_iter().take(most).try_for_each(|(name, content)| {
            let to = self.0.join(&name);
            let dir = to.parent().expect("in the project");
            names(dir, &name)?; // no link
            fs::create_dir_all(dir).map_err(|e| failed("make", dir, &e))?;
            let temporary = dir.join(format!(".{}.jobview-new", to.file_name().expect("a name").to_string_lossy()));
            ready.push((temporary.clone(), to));
            let write = || -> std::io::Result<()> {
                match content {
                    Content::CopyOf(from) => drop_result(fs::copy(from, &temporary)),
                    Content::Text(text) => {
                        // As the file was, so that git doesn't see every line as changed.
                        let text = if texts.get(&name).is_some_and(|t| t.contains("\r\n")) { text.replace('\n', "\r\n") } else { text };
                        let mut file = fs::File::create(&temporary)?;
                        file.write_all(text.as_bytes())?;
                        file.sync_all()
                    }
                }
            };
            write().map_err(|e| failed("write", &self.0.join(&name), &e))
        });
        if let Err(e) = made {
            ready.iter().for_each(|(temporary, _)| _ = fs::remove_file(temporary));
            return Err(e);
        }
        for (temporary, to) in &ready {
            fs::rename(temporary, to).map_err(|e| failed("write", to, &e))?;
        }
        for name in drop.iter().take(most.saturating_sub(ready.len())) {
            let path = self.0.join(name);
            fs::remove_file(&path).map_err(|e| failed("remove", &path, &e))?;
            // The folder of a part's models, once it is empty.
            if name.starts_with(MODELS) {
                let _ = fs::remove_dir(path.parent().expect("in the project"));
            }
        }
        Ok(())
    }

    /// Writes a new project. Only into a folder that is new or empty: a repository without any files counts as that.
    pub fn create(&self, project: &Project) -> Res<()> {
        fs::create_dir_all(&self.0).map_err(|e| failed("make", &self.0, &e))?;
        let there = fs::read_dir(&self.0).map_err(|e| failed("read", &self.0, &e))?.flatten().map(|e| e.file_name());
        if let Some(name) = there.into_iter().find(|n| n != ".git" && n != ".DS_Store") {
            return Err(format!("{} isn't empty: there is {} in it. Choose an empty folder, or make a new one.", self.0.display(), name.to_string_lossy()));
        }
        let (mut put, _) = Self::changes(&Project::default(), project)?;
        // Last, so that it is no project until all of it is there.
        put.sort_by_key(|(name, _)| name == MAIN);
        self.carry_out(put, vec![], &Texts::new(), usize::MAX)
    }
}

fn drop_result<T>(result: std::io::Result<T>) -> std::io::Result<()> {
    result.map(drop)
}

/// Holds off the other JobView, such as `jobview mcp`, from reading until writing. Gone when it is dropped.
pub fn lock(data: &Path, project: &Path) -> Res<fs::File> {
    let dir = data.join("locks");
    fs::create_dir_all(&dir).map_err(|e| failed("make", &dir, &e))?;
    let project = fs::canonicalize(project).unwrap_or_else(|_| project.into());
    let path = dir.join(format!("{}.lock", digest(&project.to_string_lossy())));
    let file = fs::OpenOptions::new().create(true).write(true).truncate(false).open(&path).map_err(|e| failed("open", &path, &e))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(10)),
            Err(fs::TryLockError::WouldBlock) => return Err("Another JobView is writing to this project. Try again.".into()),
            Err(fs::TryLockError::Error(e)) => return Err(failed("lock", &path, &e)),
        }
    }
}

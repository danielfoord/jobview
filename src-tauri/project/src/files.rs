//! A project: a folder of plain text files, which people and other programs may edit too.
//!
//! ```text
//! jobview.toml       its name and stages
//! parts.toml         every part, and where it can be bought
//! purchases.toml     what was bought
//! orders/WO-001.toml one for each works order
//! designs/<part>.toml what the design of a part is based on
//! models/<part>/     3D models of a part, each under its own name
//! design-rules.md    what holds for the design of every part, for whoever draws them
//! ```
//!
//! A file that can't be read is named with its line, and nothing is written until it is right. Only files whose
//! content changes are written, so the ones that somebody laid out by hand stay as they are.

use indexmap::IndexMap;
use jobview_domain::{About, Design, ModelFile, Order, Part, Project, Purchase, digest, is_key, is_model, number_of, order_key};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[cfg(feature = "write")]
mod write;
#[cfg(feature = "write")]
pub use write::lock;

type Res<T> = Result<T, String>;

pub const MAIN: &str = "jobview.toml";
/// What holds for every part that is designed, in the user's own words. JobView only passes it on.
pub const RULES: &str = "design-rules.md";
const PARTS: &str = "parts.toml";
const PURCHASES: &str = "purchases.toml";
const ORDERS: &str = "orders";
const DESIGNS: &str = "designs";
pub(crate) const MODELS: &str = "models";
/// The newest that this reads. 2: a works order can have a `kind`, and a part a `material` or `bare_board`.
/// 3: a part can have `fits`. 4: a part can have a design, with its revisions. 5: a revision can have checks, and the
/// project a printer. 6: a revision can have a trial piece.
const FORMAT: i64 = 6;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Parts {
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Purchases {
    #[serde(default)]
    purchases: Vec<Purchase>,
}

// ------------------------------------------------------------------ text

/// Reads one file. What is wrong is said with the line it is on.
fn parse<T: DeserializeOwned>(name: &str, text: &str) -> Res<T> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let bad = |line: usize, what: &str| format!("{name}, line {line}: {what}");
    if let Some(at) = text.lines().position(|l| l.starts_with("<<<<<<< ")) {
        return Err(bad(at + 1, "git couldn't merge two versions of this file. Keep the lines that are right, and take out the <<<<<<<, ======= and >>>>>>> ones."));
    }
    toml::from_str(&text).map_err(|e| {
        let start = e.span().map_or(0, |s| s.start.min(text.len()));
        bad(text.as_bytes()[..start].iter().filter(|b| **b == b'\n').count() + 1, &e.message().replace('\n', ", "))
    })
}

/// The nth line that gives this key.
fn line_of(text: &str, key: &str, nth: usize) -> usize {
    let has = |l: &str| l.trim_start().strip_prefix("key").and_then(|r| r.trim_start().strip_prefix('=')).is_some_and(|v| v.to_lowercase().contains(&key.to_lowercase()));
    text.lines().enumerate().filter(|(_, l)| has(l)).nth(nth).map_or(1, |(n, _)| n + 1)
}

// ------------------------------------------------------------------ the folder

/// The files as they were read, by their paths in the folder.
pub type Texts = HashMap<String, String>;

pub struct Folder(pub PathBuf);

/// The names in a folder. Nothing if it isn't there. A link could lead out of the project, so it isn't followed.
fn names(dir: &Path, shown: &str) -> Res<Vec<String>> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Ok(m) if m.is_symlink() => return Err(format!("{shown} is a link. JobView doesn't follow links out of the project: put the real folder there.")),
        _ => {}
    }
    let all = fs::read_dir(dir).and_then(|all| all.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>());
    let mut all = all.map_err(|e| format!("{shown} can't be read: {e}"))?;
    all.retain(|n| !n.starts_with('.'));
    all.sort();
    Ok(all)
}

impl Folder {
    pub fn is_project(&self) -> bool {
        self.0.join(MAIN).is_file()
    }

    /// Nothing if it isn't there.
    fn text(&self, name: &str, texts: &mut Texts) -> Res<Option<String>> {
        let path = self.0.join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Ok(m) if m.is_symlink() => return Err(format!("{name} is a link. JobView doesn't follow links out of the project: put the real file there.")),
            _ => {}
        }
        let bytes = fs::read(&path).map_err(|e| format!("{name} can't be read: {e}"))?;
        let text = String::from_utf8(bytes).map_err(|e| {
            let line = e.as_bytes()[..e.utf8_error().valid_up_to()].iter().filter(|b| **b == b'\n').count() + 1;
            format!("{name}, line {line}: that isn't UTF-8 text")
        })?;
        texts.insert(name.into(), text.clone());
        Ok(Some(text))
    }

    /// The project's own rules for its designs. Nothing if it has none.
    pub fn rules(&self) -> Res<Option<String>> {
        self.text(RULES, &mut Texts::new())
    }

    /// All of it, or everything that is wrong, one a line.
    pub fn read(&self) -> Res<(Project, Texts)> {
        let mut texts = Texts::new();
        let mut wrong = Vec::new();
        let mut p = Project::default();
        fn take<T: DeserializeOwned>(name: &str, text: Res<Option<String>>, wrong: &mut Vec<String>) -> Option<(T, String)> {
            text.and_then(|t| t.map(|t| Ok((parse(name, &t)?, t))).transpose()).unwrap_or_else(|e| {
                wrong.push(e);
                None
            })
        }
        let main = self.text(MAIN, &mut texts);
        if let Ok(None) = main {
            return Err(format!("There is no {MAIN} in {}, so it isn't a JobView project.", self.0.display()));
        }
        if let Ok(Some(text)) = &main
            && toml::from_str::<toml::Table>(text).is_ok_and(|t| t.get("format").and_then(toml::Value::as_integer) > Some(FORMAT))
        {
            return Err("This project was made by a newer version of JobView. Update JobView to open it.".into());
        }
        p.about = take::<About>(MAIN, main, &mut wrong).map(|t| t.0).unwrap_or_default();
        if let Some((parts, text)) = take::<Parts>(PARTS, self.text(PARTS, &mut texts), &mut wrong) {
            // As folders in `models`, Lid and lid are one on some systems.
            let mut seen: HashMap<String, usize> = HashMap::new();
            for part in &parts.parts {
                let n = seen.entry(part.key.to_lowercase()).and_modify(|n| *n += 1).or_insert(0);
                if *n > 0 {
                    wrong.push(format!("{PARTS}, line {}: there is another part with the key `{}`", line_of(&text, &part.key, *n), part.key));
                }
            }
            p.parts = parts.parts;
        }
        p.purchases = take::<Purchases>(PURCHASES, self.text(PURCHASES, &mut texts), &mut wrong).map(|t| t.0.purchases).unwrap_or_default();
        let files = names(&self.0.join(ORDERS), ORDERS).unwrap_or_else(|e| {
            wrong.push(e);
            vec![]
        });
        for name in files.iter().filter(|n| n.ends_with(".toml")) {
            let shown = format!("{ORDERS}/{name}");
            let stem = name.trim_end_matches(".toml");
            let Some(number) = number_of(stem).filter(|n| order_key(*n) == stem) else {
                wrong.push(format!("{shown}: a works order's file is named after its number, such as WO-012.toml"));
                continue;
            };
            if let Some((order, text)) = take::<Order>(&shown, self.text(&shown, &mut texts), &mut wrong) {
                let twice = order.steps.iter().enumerate().find(|(n, s)| order.steps[..*n].iter().any(|x| x.text == s.text));
                if let Some((n, step)) = twice {
                    let line = text.lines().enumerate().filter(|(_, l)| l.trim() == "[[steps]]").nth(n).map_or(1, |(n, _)| n + 1);
                    wrong.push(format!("{shown}, line {line}: the step “{}” is there twice", step.text));
                }
                p.orders.push(Order { key: order_key(number), ..order });
            }
        }
        p.orders.sort_by_key(|o| number_of(&o.key));
        let files = names(&self.0.join(DESIGNS), DESIGNS).unwrap_or_else(|e| {
            wrong.push(e);
            vec![]
        });
        for name in files.iter().filter(|n| n.ends_with(".toml")) {
            let shown = format!("{DESIGNS}/{name}");
            let part = name.trim_end_matches(".toml");
            if !is_key(part) {
                wrong.push(format!("{shown}: a design's file is named after the key of its part, such as lid.toml"));
                continue;
            }
            if let Some((design, text)) = take::<Design>(&shown, self.text(&shown, &mut texts), &mut wrong) {
                let mut seen = HashMap::new();
                let keys = design.requirements.iter().map(|r| &r.key).chain(design.findings.iter().map(|f| &f.key)).chain(design.decisions.iter().map(|d| &d.key));
                for key in keys {
                    let n = seen.entry(key.clone()).and_modify(|n| *n += 1).or_insert(0);
                    if *n > 0 {
                        wrong.push(format!("{shown}, line {}: {key} is there twice", line_of(&text, &format!("\"{key}\""), *n)));
                    }
                }
                let astray = design.revisions.iter().enumerate().find(|(n, r)| r.number as usize != n + 1);
                if let Some((n, r)) = astray {
                    let line = text.lines().enumerate().filter(|(_, l)| l.trim() == "[[revisions]]").nth(n).map_or(1, |(n, _)| n + 1);
                    wrong.push(format!("{shown}, line {line}: revision {} should have the number {}", r.number, n + 1));
                }
                p.designs.push(Design { part: part.into(), ..design });
            }
        }
        p.designs.sort_by(|a, b| a.part.cmp(&b.part));
        p.models = self.models().unwrap_or_else(|e| {
            wrong.push(e);
            IndexMap::new()
        });
        if wrong.is_empty() { Ok((p, texts)) } else { Err(wrong.join("\n")) }
    }

    fn models(&self) -> Res<IndexMap<String, Vec<ModelFile>>> {
        let mut all = IndexMap::new();
        let dir = self.0.join(MODELS);
        for part in names(&dir, MODELS)? {
            let dir = dir.join(&part);
            // Something else that somebody put there, or a link, which isn't followed.
            if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                continue;
            }
            let files = names(&dir, &format!("{MODELS}/{part}"))?;
            let files: Vec<_> = files.into_iter().filter_map(|name| model_at(dir.join(&name), name)).collect();
            if !files.is_empty() {
                all.insert(part, files);
            }
        }
        Ok(all)
    }

    /// Other once a file of the project has been changed, added or taken away, or something was committed.
    pub fn stamp(&self) -> i64 {
        let mut all = String::new();
        let mut look = |path: PathBuf| {
            let meta = fs::symlink_metadata(&path).ok();
            let at = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            all += &format!("{} {:?} {:?}\n", path.display(), at, meta.map(|m| m.len()));
        };
        for name in [MAIN, PARTS, PURCHASES, RULES, ".git/HEAD", ".git/index", ".git/logs/HEAD"] {
            look(self.0.join(name));
        }
        for dir in [ORDERS, DESIGNS] {
            for file in names(&self.0.join(dir), dir).unwrap_or_default() {
                look(self.0.join(dir).join(file));
            }
        }
        for part in names(&self.0.join(MODELS), MODELS).unwrap_or_default() {
            let dir = self.0.join(MODELS).join(part);
            if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                names(&dir, "").unwrap_or_default().into_iter().for_each(|file| look(dir.join(file)));
            }
        }
        digest(&all)
    }
}

/// Nothing if it isn't a model file, or is a link.
pub fn model_at(path: PathBuf, name: String) -> Option<ModelFile> {
    let meta = fs::symlink_metadata(&path).ok().filter(|m| m.is_file() && is_model(&path))?;
    Some(ModelFile { version: version(&meta), name, path })
}

pub fn version(meta: &fs::Metadata) -> String {
    let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    format!("{changed}-{}", meta.len())
}

/// Whether a path in the project is one of JobView's own files. Only those are ever committed.
pub fn is_own(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>()[..] {
        [name] => [MAIN, PARTS, PURCHASES, RULES].contains(&name),
        [ORDERS, name] => name.strip_suffix(".toml").and_then(number_of).is_some(),
        [DESIGNS, name] => name.strip_suffix(".toml").is_some_and(is_key),
        [MODELS, part, name] => is_key(part) && !name.starts_with('.') && is_model(Path::new(name)),
        _ => false,
    }
}

/// The project in this folder, or in one above it.
pub fn around(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|f| f.join(MAIN).is_file()).map(Path::to_path_buf)
}

/// The project that somebody in this folder means, or that a file belongs to: the one it is in, or else the only one
/// directly in the repository, such as `workshop/` beside the design.
pub fn near(path: &Path) -> Option<PathBuf> {
    around(path).or_else(|| {
        let all = fs::read_dir(repository(path)?).ok()?.flatten().map(|e| e.path());
        let mut all = all.filter(|f| f.join(MAIN).is_file());
        all.next().filter(|_| all.next().is_none())
    })
}

/// The repository that a folder is in. In a worktree `.git` is a file.
fn repository(folder: &Path) -> Option<&Path> {
    folder.ancestors().find(|f| f.join(".git").exists())
}

/// Where the design's files are named from: the repository, or the project's own folder if it is in none.
pub fn design(project: &Path) -> &Path {
    repository(project).unwrap_or(project)
}

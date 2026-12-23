//! A project: a folder of plain text files, which people and other programs may edit too.
//!
//! ```text
//! jobview.toml       its name and stages
//! parts.toml         every part, and where it can be bought
//! purchases.toml     what was bought
//! orders/WO-001.toml one for each works order
//! models/<part>/     3D models of a part, each under its own name
//! ```
//!
//! A file that can't be read is named with its line, and nothing is written until it is right. Only files whose
//! content changes are written, so the ones that somebody laid out by hand stay as they are.

use indexmap::IndexMap;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;
pub type Quantities = IndexMap<String, f64>;

pub const MAIN: &str = "jobview.toml";
const PARTS: &str = "parts.toml";
const PURCHASES: &str = "purchases.toml";
const ORDERS: &str = "orders";
const MODELS: &str = "models";
const FORMAT: i64 = 1;
const HEADER: &str = "# JobView writes this file, and you can edit it too. Lines like this one aren't kept.\n\n";

pub const POUNDS: &str = "GBP";

/// `jobview.toml`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub format: i64,
    pub name: String,
    /// The part that is the whole build.
    pub root: String,
    /// In the order of work.
    pub stages: Vec<String>,
    /// The highest number that a works order ever had, so that none is used again.
    #[serde(default)]
    pub last_order: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(deserialize_with = "key")]
    pub key: String,
    pub name: String,
    /// By a works order. It isn't bought.
    #[serde(default)]
    pub made: bool,
    /// A trial piece: made and tested, but not part of the finished thing.
    #[serde(default)]
    pub trial: bool,
    /// One is enough for every order, like a roll of tape.
    #[serde(default)]
    pub shared: bool,
    pub category: String,
    /// The maker's part number.
    #[serde(default)]
    pub mpn: String,
    #[serde(default)]
    pub unit: String,
    /// How many come together. Prices are for one pack.
    #[serde(default = "one", deserialize_with = "above_zero")]
    pub pack: f64,
    /// The works order that must be finished before this is bought.
    #[serde(default, rename = "do_not_order_before", deserialize_with = "maybe_order")]
    pub gate: Option<String>,
    /// No longer needed, or replaced.
    #[serde(default)]
    pub retired: bool,
    #[serde(default)]
    pub replaced_by: Option<String>,
    /// Markdown.
    #[serde(default)]
    pub comments: String,
    /// Somebody looked for it and found nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searched: Option<Search>,
    /// Where it can be bought. It is bought from the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// What it looks like: files of the design, by their paths in the repository. The best one is first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design_files: Vec<DesignFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    #[serde(deserialize_with = "date")]
    pub on: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Worked out from the rest, for the pages. Not in the file.
    #[serde(default, skip_deserializing)]
    pub id: i64,
    #[serde(default)]
    pub shop: String,
    #[serde(default, deserialize_with = "link")]
    pub url: String,
    /// For one pack, as quoted. None means unknown.
    #[serde(default, deserialize_with = "maybe_amount")]
    pub price: Option<f64>,
    /// Three letters. Pounds if left out. Nothing is ever converted.
    #[serde(default = "pounds", deserialize_with = "currency")]
    pub currency: String,
    #[serde(default, deserialize_with = "maybe_date")]
    pub checked_on: String,
}

/// A STEP, STL, OBJ or 3MF file of the design.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignFile {
    #[serde(deserialize_with = "inside")]
    pub file: String,
    /// Which parts of the file it is: those with this name, or whose name starts with it. Empty for all.
    #[serde(default)]
    pub parts: Vec<String>,
}

/// `orders/WO-001.toml`. The name of the file is its number, and what others call it by.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// `WO-001`. Not in the file.
    #[serde(default, skip_deserializing)]
    pub key: String,
    pub name: String,
    pub stage: String,
    /// The part it makes. A check or a decision makes nothing.
    #[serde(default, rename = "makes")]
    pub item: Option<String>,
    #[serde(default = "one", rename = "quantity", deserialize_with = "above_zero")]
    pub qty: f64,
    /// The design's file that it is about.
    #[serde(default, rename = "file")]
    pub source: String,
    /// Why it can't be done yet.
    #[serde(default)]
    pub hold: String,
    /// The works orders that must be done first.
    #[serde(default, deserialize_with = "orders")]
    pub after: Vec<String>,
    /// None if it hasn't been started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Progress>,
    #[serde(default, deserialize_with = "some_date")]
    pub started_on: Option<String>,
    #[serde(default, deserialize_with = "some_date")]
    pub done_on: Option<String>,
    /// Markdown.
    #[serde(default)]
    pub comments: String,
    /// Used up by the order. For all that it makes together.
    #[serde(default, deserialize_with = "quantities")]
    pub parts: Quantities,
    /// Must be there, but isn't used up.
    #[serde(default, deserialize_with = "quantities")]
    pub needs: Quantities,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Progress {
    Started,
    Done,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purchase {
    /// Worked out from the rest, for the pages. Not in the file.
    #[serde(default, skip_deserializing)]
    pub id: i64,
    #[serde(rename = "part", deserialize_with = "key")]
    pub item: String,
    /// Of the parts, not of the packs.
    #[serde(default = "one", rename = "quantity", deserialize_with = "above_zero")]
    pub qty: f64,
    /// Pounds, for all of them together. None means unknown.
    #[serde(default, deserialize_with = "maybe_amount")]
    pub paid: Option<f64>,
    #[serde(default, rename = "shop")]
    pub supplier: String,
    #[serde(deserialize_with = "date")]
    pub ordered_on: String,
    #[serde(default, deserialize_with = "some_date")]
    pub arrived_on: Option<String>,
}

/// A file in `models`. One that is only to be added is still where the user has it.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    pub name: String,
    pub path: PathBuf,
    /// Other when the file has changed.
    pub version: String,
}

/// All of it, as read from the folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    pub about: About,
    pub parts: Vec<Part>,
    /// By number.
    pub orders: Vec<Order>,
    pub purchases: Vec<Purchase>,
    /// By part.
    pub models: IndexMap<String, Vec<ModelFile>>,
}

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

// ------------------------------------------------------------------ what a value may be

pub fn number_of(order: &str) -> Option<i64> {
    let digits = order.strip_prefix("WO-")?;
    (digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?.filter(|n| *n > 0)
}

pub fn order_key(number: i64) -> String {
    format!("WO-{number:03}")
}

/// It names a folder in `models`, on every system. So it can't lead anywhere else either.
pub fn is_key(key: &str) -> bool {
    let stem = key.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |of: &str| stem.strip_prefix(of).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    !key.is_empty()
        && key.chars().count() <= 100
        && key.len() <= 240
        && !key.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !key.starts_with(['.', ' '])
        && !key.ends_with(['.', ' '])
        && !reserved
}

/// `YYYY-MM-DD`, and a day that there is.
pub fn is_date(text: &str) -> bool {
    text.len() == 10 && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

pub fn is_link(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(|c: char| c.is_control() || c.is_whitespace())
}

pub fn is_currency(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

fn one() -> f64 {
    1.0
}

fn pounds() -> String {
    POUNDS.into()
}

fn checked<'de, D: Deserializer<'de>, T: Deserialize<'de>>(from: D, fits: impl Fn(&T) -> bool, what: &str) -> Result<T, D::Error> {
    let value = T::deserialize(from)?;
    if fits(&value) { Ok(value) } else { Err(D::Error::custom(what)) }
}

const NO_KEY: &str = "that isn't a key: it can't be empty or longer than 100 characters, start with a dot or a space, end with one, or have any of < > : \" / \\ | ? * in it";
const NO_DATE: &str = "that isn't a date, such as \"2027-01-31\"";
const NO_ORDER: &str = "that isn't a works order, such as \"WO-012\"";

fn key<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_key(t), NO_KEY)
}
fn above_zero<'de, D: Deserializer<'de>>(from: D) -> Result<f64, D::Error> {
    checked(from, |v: &f64| v.is_finite() && *v > 0.0, "that must be more than 0")
}
fn maybe_amount<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    checked(from, |v: &f64| v.is_finite() && *v >= 0.0, "that isn't an amount of money").map(Some)
}
fn link<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| t.is_empty() || is_link(t), "a link must start with https:// and have no spaces")
}
fn currency<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_currency(t), "a currency is three capital letters, such as \"USD\"")
}
fn date<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_date(t), NO_DATE)
}
fn maybe_date<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| t.is_empty() || is_date(t), NO_DATE)
}
fn some_date<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    date(from).map(Some)
}
fn maybe_order<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let text = String::deserialize(from)?;
    number_of(&text).map(|n| Some(order_key(n))).ok_or_else(|| D::Error::custom(NO_ORDER))
}
fn orders<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    let all = Vec::<String>::deserialize(from)?;
    all.iter().map(|t| number_of(t).map(order_key).ok_or_else(|| D::Error::custom(format!("`{t}`: {NO_ORDER}")))).collect()
}
fn quantities<'de, D: Deserializer<'de>>(from: D) -> Result<Quantities, D::Error> {
    let all = Quantities::deserialize(from)?;
    match all.iter().find(|(k, q)| !is_key(k) || !(q.is_finite() && **q > 0.0)) {
        Some((k, _)) if !is_key(k) => Err(D::Error::custom(format!("`{k}`: {NO_KEY}"))),
        Some((k, _)) => Err(D::Error::custom(format!("the quantity of `{k}` must be more than 0"))),
        None => Ok(all),
    }
}
/// A path in the repository, and not out of it.
fn inside<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    use std::path::Component;
    let fits = |t: &String| !t.is_empty() && !t.contains([':', '\\']) && Path::new(t).components().all(|c| matches!(c, Component::Normal(_)));
    checked(from, fits, "write a file of the design by its path in the repository, like panel/face.step")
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

/// The nth line that gives this key.
fn line_of(text: &str, key: &str, nth: usize) -> usize {
    let has = |l: &str| l.trim_start().strip_prefix("key").and_then(|r| r.trim_start().strip_prefix('=')).is_some_and(|v| v.to_lowercase().contains(&key.to_lowercase()));
    text.lines().enumerate().filter(|(_, l)| has(l)).nth(nth).map_or(1, |(n, _)| n + 1)
}

/// The same for the same text in every version of JobView. Small enough for a number in JavaScript.
pub fn digest(text: &str) -> i64 {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    ((hash ^ (hash >> 53)) & ((1 << 53) - 1)).max(1) as i64
}

/// A number for each that comes from what it says, so that a page that is behind can't mean another one.
pub fn ids<T: Serialize>(of: &str, all: &[T]) -> Vec<i64> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    all.iter()
        .map(|one| {
            let text = format!("{of} {}", serde_json::to_string(one).expect("plain data"));
            let n = seen.entry(text.clone()).and_modify(|n| *n += 1).or_insert(0);
            digest(&format!("{text} {n}"))
        })
        .collect()
}

// ------------------------------------------------------------------ the folder

/// The files as they were read, by their paths in the folder.
pub type Texts = HashMap<String, String>;

/// What to write, by paths in the folder.
type Files = Vec<(String, Content)>;

enum Content {
    Text(String),
    CopyOf(PathBuf),
}

pub struct Folder(pub PathBuf);

fn failed(what: &str, path: &Path, e: &std::io::Error) -> String {
    format!("Can't {what} {}: {e}", path.display())
}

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
            let files: Vec<_> = files.into_iter().filter_map(|name| ModelFile::at(dir.join(&name), name)).collect();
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
        for name in [MAIN, PARTS, PURCHASES, ".git/HEAD", ".git/index", ".git/logs/HEAD"] {
            look(self.0.join(name));
        }
        for file in names(&self.0.join(ORDERS), ORDERS).unwrap_or_default() {
            look(self.0.join(ORDERS).join(file));
        }
        for part in names(&self.0.join(MODELS), MODELS).unwrap_or_default() {
            let dir = self.0.join(MODELS).join(part);
            if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                names(&dir, "").unwrap_or_default().into_iter().for_each(|file| look(dir.join(file)));
            }
        }
        digest(&all)
    }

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
        if before.about != after.about {
            put.push(text(MAIN, &after.about)?);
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
        if before.purchases != after.purchases {
            let bought = Purchases { purchases: after.purchases.clone() };
            let content = text_of(&bought)?;
            if parse::<Purchases>(PURCHASES, &content)?.purchases != bought.purchases {
                return Err(format!("{PURCHASES} can't be written so that it reads the same."));
            }
            put.push((PURCHASES.into(), Content::Text(content)));
        }
        drop.extend(before.orders.iter().filter(|o| !after.orders.iter().any(|x| x.key == o.key)).map(|o| format!("{ORDERS}/{}.toml", o.key)));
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

    /// As if the computer stopped after so many files. Says whether that was all of them.
    #[cfg(test)]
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
        let about = About { format: FORMAT, ..project.about.clone() };
        let (mut put, _) = Self::changes(&Project::default(), &Project { about, ..project.clone() })?;
        // Last, so that it is no project until all of it is there.
        put.sort_by_key(|(name, _)| name == MAIN);
        self.carry_out(put, vec![], &Texts::new(), usize::MAX)
    }
}

fn drop_result<T>(result: std::io::Result<T>) -> std::io::Result<()> {
    result.map(drop)
}

impl ModelFile {
    /// Nothing if it isn't a model file, or is a link.
    pub fn at(path: PathBuf, name: String) -> Option<Self> {
        let meta = fs::symlink_metadata(&path).ok().filter(|m| m.is_file() && stepview_loader::is_model(&path))?;
        Some(Self { version: version(&meta), name, path })
    }
}

pub fn version(meta: &fs::Metadata) -> String {
    let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    format!("{changed}-{}", meta.len())
}

/// Whether a path in the project is one of JobView's own files. Only those are ever committed.
pub fn is_own(path: &str) -> bool {
    match path.split('/').collect::<Vec<_>>()[..] {
        [name] => [MAIN, PARTS, PURCHASES].contains(&name),
        [ORDERS, name] => name.strip_suffix(".toml").and_then(number_of).is_some(),
        [MODELS, part, name] => is_key(part) && !name.starts_with('.') && stepview_loader::is_model(Path::new(name)),
        _ => false,
    }
}

/// The project in this folder, or in one above it.
pub fn around(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|f| f.join(MAIN).is_file()).map(Path::to_path_buf)
}

/// The project that somebody in this folder means: the one it is in, or else the only one directly in the repository,
/// such as `workshop/` beside the design.
pub fn near(folder: &Path) -> Option<PathBuf> {
    around(folder).or_else(|| {
        let all = fs::read_dir(repository(folder)?).ok()?.flatten().map(|e| e.path());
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

/// A key for something new, from its name.
pub fn new_key(name: &str, taken: &HashSet<String>) -> String {
    let words: Vec<_> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(6).map(String::from).collect();
    let slug: String = if words.is_empty() { "part".into() } else { words.join("-").chars().take(60).collect() };
    let with = |n: usize| if n == 1 { slug.clone() } else { format!("{slug}-{n}") };
    (1..).map(with).find(|k| is_key(k) && !taken.contains(k)).expect("there is always another number")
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

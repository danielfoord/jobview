//! Reads a project's plan file and the repository it describes into a [`Snapshot`]:
//! every part, what goes into what, and every works order.

use indexmap::IndexMap;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

type Res<T> = Result<T, String>;
type Quantities = IndexMap<String, f64>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub name: String,
    pub root: String,
    /// Where an issue's page is, but for its number.
    pub tracker: String,
    /// The commit of the project the quantities were read from.
    pub commit: String,
    pub stages: Vec<String>,
    pub items: Vec<Item>,
    pub lines: Vec<Line>,
    pub orders: Vec<Order>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub key: String,
    pub name: String,
    pub made: bool,
    /// A trial piece: made and tested, but not part of the finished thing.
    pub trial: bool,
    /// One is enough for every order, like a roll of tape.
    pub shared: bool,
    pub category: String,
    pub mpn: String,
    pub unit: String,
    /// How many come together. The price is for one pack.
    pub pack: f64,
    pub price: Option<f64>,
    pub price_date: String,
    pub supplier: String,
    pub url: String,
    pub note: String,
    pub issue: Option<u32>,
    /// The order that must be finished before this is bought.
    pub gate: Option<String>,
    /// What it looks like. The best one is first.
    pub models: Vec<Model>,
    /// The user no longer needs it, or has another in its place. A plan never says so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub retired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
}

/// A STEP, STL, OBJ or 3MF file of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub file: String,
    /// Which parts of the file it is: those with this name, or whose name starts with it. Empty for all.
    #[serde(default)]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub parent: String,
    pub child: String,
    pub qty: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    pub key: String,
    /// What it makes. A check or a decision makes nothing.
    pub item: Option<String>,
    pub qty: f64,
    pub name: String,
    pub stage: String,
    pub issue: Option<u32>,
    pub hold: String,
    pub note: String,
    pub source: String,
    pub after: Vec<String>,
    /// Used up by the order.
    pub parts: Quantities,
    /// Must be there, but isn't used up.
    pub needs: Quantities,
    pub steps: Vec<String>,
}

// ------------------------------------------------------------------ the plan file

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    name: String,
    root: String,
    #[serde(default)]
    tracker: String,
    stages: Vec<String>,
    #[serde(default)]
    names: IndexMap<String, String>,
    #[serde(default)]
    alias: IndexMap<String, (String, f64)>,
    #[serde(default)]
    split: IndexMap<String, Quantities>,
    #[serde(default)]
    profile: IndexMap<String, f64>,
    #[serde(default)]
    buy: Vec<Buy>,
    #[serde(default)]
    job: Vec<Work>,
    #[serde(default)]
    make: Vec<Work>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Buy {
    key: String,
    name: String,
    category: String,
    #[serde(default)]
    mpn: String,
    #[serde(default)]
    unit: String,
    pack: Option<f64>,
    price: Option<f64>,
    #[serde(default)]
    date: String,
    #[serde(default)]
    supplier: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    note: String,
    issue: Option<u32>,
    gate: Option<String>,
    #[serde(default)]
    share: bool,
    #[serde(default)]
    models: Vec<Model>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    key: String,
    name: String,
    stage: String,
    issue: Option<u32>,
    #[serde(default)]
    trial: bool,
    #[serde(default)]
    note: String,
    #[serde(default)]
    hold: String,
    #[serde(default)]
    after: Vec<String>,
    /// Every lot waits for the one before it. This one also waits for the lot before it of another item.
    lot_after: Option<String>,
    #[serde(default)]
    parts: Quantities,
    #[serde(default)]
    needs: Quantities,
    /// Quantity of each order, when the total is made in more than one.
    lots: Option<Vec<f64>>,
    #[serde(default)]
    steps: Vec<String>,
    /// "file.md#Heading": a numbered list.
    steps_from: Option<String>,
    #[serde(default)]
    after_steps: Vec<String>,
    /// "file.md#Heading": a table with the columns "Bought part" and "Quantity".
    table: Option<String>,
    /// A circuit board's parts list.
    board: Option<String>,
    /// `file` = a 3MF file; the rest = colour in the file: filament.
    print: Option<IndexMap<String, String>>,
    cuts: Option<String>,
    hardware: Option<String>,
    /// For the cuts and hardware: the order that must be finished before they are bought.
    gate: Option<String>,
    /// Besides the print file and the board's own model, which are found by themselves.
    #[serde(default)]
    models: Vec<Model>,
}

// ------------------------------------------------------------------ building the snapshot

/// `repo`: the root of the project the plan's paths are relative to.
pub fn read(plan_file: &Path, repo: &Path) -> Res<Snapshot> {
    let text = std::fs::read_to_string(plan_file).map_err(|e| format!("{}: {e}", plan_file.display()))?;
    let plan: Plan = toml::from_str(&text).map_err(|e| format!("{}: {e}", plan_file.display()))?;
    let mut items: IndexMap<String, Item> = IndexMap::new();
    for b in &plan.buy {
        let item = Item {
            key: b.key.clone(),
            name: b.name.clone(),
            shared: b.share,
            category: b.category.clone(),
            mpn: b.mpn.clone(),
            unit: b.unit.clone(),
            pack: b.pack.unwrap_or(1.0),
            price: b.price,
            price_date: b.date.clone(),
            supplier: b.supplier.clone(),
            url: b.url.clone(),
            note: b.note.clone(),
            issue: b.issue,
            gate: b.gate.clone(),
            models: b.models.clone(),
            ..Default::default()
        };
        if items.insert(b.key.clone(), item).is_some() {
            return Err(format!("`{}` is in the plan twice.", b.key));
        }
    }

    let mut made: IndexMap<&str, Quantities> = IndexMap::new();
    for w in &plan.make {
        let parts = parts_of(w, &plan, repo, &mut items).map_err(|e| format!("{}: {e}", w.key))?;
        made.insert(&w.key, parts);
        let item = Item {
            key: w.key.clone(),
            name: w.name.clone(),
            made: true,
            trial: w.trial,
            category: w.stage.clone(),
            pack: 1.0,
            issue: w.issue,
            models: models_of(w, repo),
            ..Default::default()
        };
        if items.insert(w.key.clone(), item).is_some() {
            return Err(format!("`{}` is in the plan twice.", w.key));
        }
    }
    for (parent, parts) in &made {
        for (child, qty) in parts {
            if !items.contains_key(child) {
                return Err(format!("{parent} uses `{child}`, which the plan doesn't describe."));
            }
            if !(qty.is_finite() && *qty > 0.0) {
                return Err(format!("{parent} uses {qty} of `{child}`."));
            }
        }
    }

    let mut names = HashMap::new();
    for i in items.values() {
        for m in &i.models {
            check_model(m, repo, &mut names).map_err(|e| format!("{}: {}: {e}", i.key, m.file))?;
        }
    }

    let total = totals(&plan, &made)?;
    if let Some(unused) = items.keys().find(|k| !total.contains_key(k.as_str())) {
        return Err(format!("nothing uses `{unused}`."));
    }

    let mut orders = Vec::new();
    for (w, is_job) in plan.job.iter().map(|w| (w, true)).chain(plan.make.iter().map(|w| (w, false))) {
        let qty = if is_job { 1.0 } else { total[w.key.as_str()] };
        let lots = w.lots.clone().unwrap_or_else(|| vec![qty]);
        if (lots.iter().sum::<f64>() - qty).abs() > 1e-9 {
            return Err(format!("{} is needed {qty} times, but its lots are {lots:?}.", w.key));
        }
        let mut steps: Vec<String> = w.steps.clone();
        if let Some(from) = &w.steps_from {
            steps.extend(numbered(&section(repo, from)?).map_err(|e| format!("{from}: {e}"))?);
        }
        steps.extend(w.after_steps.iter().cloned());
        if steps.is_empty() || steps.iter().collect::<HashSet<_>>().len() != steps.len() {
            return Err(format!("{} has no steps, or the same step twice.", w.key));
        }
        let source = [&w.board, &w.cuts, &w.table, &w.steps_from].into_iter().flatten().next();
        let source = w.print.as_ref().and_then(|p| p.get("file")).or(source).cloned().unwrap_or_default();
        for (n, lot) in lots.iter().enumerate() {
            let mut order = Order {
                key: lot_key(&w.key, n, lots.len()),
                item: (!is_job).then(|| w.key.clone()),
                qty: *lot,
                name: if lots.len() == 1 { w.name.clone() } else { format!("{}, {} of {}", w.name, n + 1, lots.len()) },
                stage: w.stage.clone(),
                issue: w.issue,
                hold: w.hold.clone(),
                note: w.note.clone(),
                source: source.split('#').next().unwrap_or_default().into(),
                needs: w.needs.clone(),
                steps: steps.clone(),
                ..Default::default()
            };
            for (child, q) in made.get(w.key.as_str()).into_iter().flatten() {
                if items[child].shared {
                    order.needs.insert(child.clone(), *q);
                } else {
                    order.parts.insert(child.clone(), q * lot);
                }
            }
            for other in &w.after {
                order.after.extend(order_keys(&plan, other).ok_or_else(|| format!("{} waits for `{other}`, which isn't in the plan.", w.key))?);
            }
            if n > 0 {
                order.after.push(lot_key(&w.key, n - 1, lots.len()));
            }
            if let Some(other) = w.lot_after.as_ref().filter(|_| n > 0) {
                let keys = order_keys(&plan, other).ok_or_else(|| format!("{} waits for `{other}`, which isn't in the plan.", w.key))?;
                order.after.push(keys.get(n - 1).ok_or_else(|| format!("`{other}` has too few lots."))?.clone());
            }
            orders.push(order);
        }
    }
    let stage = |s: &str| plan.stages.iter().position(|x| x == s);
    if let Some(o) = orders.iter().find(|o| stage(&o.stage).is_none()) {
        return Err(format!("{}: there is no stage `{}`.", o.key, o.stage));
    }
    orders.sort_by_key(|o| stage(&o.stage));
    check_order(&orders, &items)?;

    let lines = made.iter().flat_map(|(p, parts)| parts.iter().map(|(c, q)| Line { parent: p.to_string(), child: c.clone(), qty: *q }));
    Ok(Snapshot {
        name: plan.name.clone(),
        root: plan.root.clone(),
        tracker: plan.tracker.clone(),
        commit: commit(repo),
        stages: plan.stages.clone(),
        lines: lines.collect(),
        items: items.into_values().collect(),
        orders,
    })
}

fn lot_key(key: &str, n: usize, of: usize) -> String {
    if of == 1 { key.into() } else { format!("{key}/{}", n + 1) }
}

fn order_keys(plan: &Plan, key: &str) -> Option<Vec<String>> {
    let w = plan.job.iter().chain(&plan.make).find(|w| w.key == key)?;
    let of = w.lots.as_ref().map_or(1, Vec::len);
    Some((0..of).map(|n| lot_key(key, n, of)).collect())
}

/// How many of everything it takes to make the root and one of each trial piece.
fn totals<'a>(plan: &'a Plan, made: &'a IndexMap<&str, Quantities>) -> Res<HashMap<&'a str, f64>> {
    fn add<'a>(key: &'a str, qty: f64, made: &'a IndexMap<&str, Quantities>, path: &mut Vec<&'a str>, total: &mut HashMap<&'a str, f64>) -> Res<()> {
        if path.contains(&key) {
            return Err(format!("`{key}` is part of itself: {}.", path.join(" > ")));
        }
        *total.entry(key).or_default() += qty;
        path.push(key);
        for (child, q) in made.get(key).into_iter().flatten() {
            add(child, q * qty, made, path, total)?;
        }
        path.pop();
        Ok(())
    }
    if !made.contains_key(plan.root.as_str()) {
        return Err(format!("the root `{}` isn't in the plan.", plan.root));
    }
    let mut total = HashMap::new();
    let trials = plan.make.iter().filter(|w| w.trial).map(|w| w.key.as_str());
    for key in std::iter::once(plan.root.as_str()).chain(trials) {
        add(key, 1.0, made, &mut Vec::new(), &mut total)?;
    }
    Ok(total)
}

/// Fails if any order could never start: it waits for itself, or for something that isn't there.
fn check_order(orders: &[Order], items: &IndexMap<String, Item>) -> Res<()> {
    let known: HashSet<&str> = orders.iter().map(|o| o.key.as_str()).collect();
    let mut left: Vec<&Order> = orders.iter().collect();
    let mut done: HashSet<&str> = HashSet::new();
    let mut stock: HashMap<&str, f64> = HashMap::new();
    for o in orders {
        for k in o.needs.keys() {
            if !items.contains_key(k) {
                return Err(format!("{} needs `{k}`, which isn't in the plan.", o.key));
            }
        }
    }
    if let Some((i, g)) = items.values().find_map(|i| i.gate.as_deref().filter(|g| !known.contains(g)).map(|g| (i, g))) {
        return Err(format!("{} waits for `{g}`, which isn't in the plan.", i.key));
    }
    loop {
        let before = left.len();
        left.retain(|o| {
            let waits = o.after.iter().all(|a| done.contains(a.as_str()));
            let have = |k: &String, q: f64| {
                let i = &items[k];
                if i.made { stock.get(k.as_str()).is_some_and(|s| *s >= q - 1e-9) } else { i.gate.as_deref().is_none_or(|g| done.contains(g)) }
            };
            if !waits || !o.parts.iter().chain(&o.needs).all(|(k, q)| have(k, *q)) {
                return true;
            }
            for (k, q) in &o.parts {
                *stock.entry(k).or_default() -= q;
            }
            if let Some(i) = &o.item {
                *stock.entry(i).or_default() += o.qty;
            }
            done.insert(&o.key);
            false
        });
        if left.is_empty() {
            return Ok(());
        }
        if left.len() == before {
            let names: Vec<_> = left.iter().map(|o| o.key.as_str()).collect();
            return Err(format!("these orders wait for each other: {}.", names.join(", ")));
        }
    }
}

fn commit(repo: &Path) -> String {
    let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(repo).args(args).output().ok().filter(|o| o.status.success());
    let text = |o: std::process::Output| String::from_utf8_lossy(&o.stdout).trim().to_string();
    let changed = git(&["status", "--porcelain"]).map(text).is_some_and(|s| !s.is_empty());
    git(&["rev-parse", "--short=9", "HEAD"]).map(text).map(|c| if changed { format!("{c}, with changes") } else { c }).unwrap_or_default()
}

// ------------------------------------------------------------------ models

fn models_of(w: &Work, repo: &Path) -> Vec<Model> {
    let whole = |file: String| Model { file, parts: vec![] };
    let print = w.print.as_ref().and_then(|p| p.get("file")).cloned();
    // KiCad's files for a board: x-bom.csv and x.step.
    let board = w.board.as_ref().and_then(|b| b.strip_suffix("-bom.csv")).map(|b| format!("{b}.step")).filter(|f| repo.join(f).is_file());
    print.into_iter().chain(board).map(whole).chain(w.models.iter().cloned()).collect()
}

/// `names`: of the parts in each STEP file, as far as they have been read.
fn check_model(m: &Model, repo: &Path, names: &mut HashMap<String, Vec<String>>) -> Res<()> {
    let file = repo.join(&m.file);
    if !stepview_loader::is_model(&file) {
        return Err("not a model file.".into());
    }
    if !file.is_file() {
        return Err("there is no such file.".into());
    }
    if m.parts.is_empty() {
        return Ok(());
    }
    if !names.contains_key(&m.file) {
        let text = std::fs::read(&file).map_err(|e| e.to_string())?;
        names.insert(m.file.clone(), products(&String::from_utf8_lossy(&text)));
    }
    match m.parts.iter().find(|p| !names[&m.file].iter().any(|n| n == *p || n.starts_with(&format!("{p} ")))) {
        Some(p) => Err(format!("it has no part `{p}`.")),
        None => Ok(()),
    }
}

/// Names of the parts in a STEP file. Quicker than loading it.
fn products(step: &str) -> Vec<String> {
    step.split("PRODUCT('").skip(1).filter_map(|rest| Some(rest.split_once('\'')?.0.to_string())).collect()
}

// ------------------------------------------------------------------ what goes into one thing

fn parts_of(w: &Work, plan: &Plan, repo: &Path, items: &mut IndexMap<String, Item>) -> Res<Quantities> {
    let mut parts = w.parts.clone();
    let mut add = |key: &str, qty: f64| *parts.entry(key.into()).or_default() += qty;
    if let Some(from) = &w.table {
        for (name, qty) in bought_parts(&section(repo, from)?, plan).map_err(|e| format!("{from}: {e}"))? {
            items.entry(name.clone()).or_insert_with(|| part(&name, &name, "Fixings", Some(111)));
            add(&name, qty);
        }
    }
    if let Some(file) = &w.board {
        for row in table::<BoardRow>(&repo.join(file))? {
            let (key, name) = row.identify();
            let name = plan.names.get(&key).cloned().unwrap_or(name);
            items.entry(key.clone()).or_insert_with(|| Item { mpn: row.mpn.clone(), ..part(&key, &name, "Electronics", Some(108)) });
            let i = &mut items[&key];
            if i.mpn.is_empty() {
                i.mpn = row.mpn.clone();
            }
            add(&key, row.qty);
        }
    }
    if let Some(print) = &w.print {
        let file = print.get("file").ok_or("the print has no file.")?;
        let volumes = volumes(&repo.join(file)).map_err(|e| format!("{file}: {e}"))?;
        for (colour, mm3) in volumes {
            let filament = print.get(&colour).ok_or_else(|| format!("{file}: no filament for `{colour}`."))?;
            // g/cm³, typical of the plastic.
            let density = if filament.starts_with("petg") { 1.27 } else { 1.24 };
            add(filament, (mm3 / 1000.0 * density).ceil());
        }
    }
    let bought = |i: Item| Item { supplier: "Motedis".into(), price_date: "2026-12-23".into(), gate: w.gate.clone(), ..i };
    if let Some(file) = &w.cuts {
        for row in table::<CutRow>(&repo.join(file))? {
            let rate = plan.profile.get(&row.profile).ok_or_else(|| format!("no price for profile `{}`.", row.profile))?;
            let name = format!("Aluminium {}, {} mm", row.profile.replace(" x ", " × "), row.length_mm);
            let item = Item {
                price: Some((rate * row.length_mm / 10.0).round() / 100.0),
                note: format!("For: {}. Price without cutting or tapping.", row.r#where),
                ..part(&name, &name, "Aluminium", Some(105))
            };
            items.insert(name.clone(), bought(item));
            add(&name, row.quantity);
        }
    }
    if let Some(file) = &w.hardware {
        for row in table::<HardwareRow>(&repo.join(file))? {
            items.insert(row.part.clone(), bought(Item { price: Some(row.pounds_each), ..part(&row.part, &capital(&row.part), "Frame hardware", Some(105)) }));
            add(&row.part, row.quantity);
        }
    }
    Ok(parts)
}

fn part(key: &str, name: &str, category: &str, issue: Option<u32>) -> Item {
    Item { key: key.into(), name: name.into(), category: category.into(), pack: 1.0, issue, ..Default::default() }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[derive(Deserialize)]
struct BoardRow {
    #[serde(rename = "Value")]
    value: String,
    #[serde(rename = "MPN")]
    mpn: String,
    #[serde(rename = "Footprint")]
    footprint: String,
    #[serde(rename = "Qty")]
    qty: f64,
}

impl BoardRow {
    /// Parts with a number go by it, whatever they are for. The rest go by value and size.
    fn identify(&self) -> (String, String) {
        let shape = self.footprint.rsplit(':').next().unwrap_or_default();
        if !self.mpn.is_empty() {
            let name = match shape {
                s if s.starts_with("SW_SPST") => format!("Push switch: {}", self.mpn),
                s if s.starts_with("Amphenol") => format!("Connector: Amphenol {}", self.mpn),
                s if s.starts_with("USB") => format!("USB-C socket: {}", self.mpn),
                s if s.starts_with("Fuse") => format!("Resettable fuse: {}, {}", self.mpn, self.value),
                s if s.starts_with("Crystal") => format!("Crystal: {}, {}", self.mpn, self.value),
                _ => self.mpn.clone(),
            };
            return (self.mpn.clone(), name);
        }
        if let Some(rest) = shape.strip_prefix("JST_") {
            // JST_GH_BM03B-GHS-TBT_1x03-1MP_P1.25mm_Vertical
            let number = rest.split('_').nth(1).unwrap_or(rest);
            return (number.into(), format!("Connector: JST {number}"));
        }
        let size = shape.split('_').nth(1).unwrap_or(shape);
        let name = match shape.split('_').next() {
            Some("R") => format!("Resistor: {} Ω, {size}", self.value.replace('k', " k").replace("  ", " ")).replace(" k Ω", " kΩ"),
            Some("C") => format!("Capacitor: {}F, {size}", self.value.replace('n', " n").replace('u', " µ").replace('p', " p")),
            _ => format!("{}, {shape}", self.value),
        };
        let name = match self.value.split_once(' ') {
            // "4.7u 50V", "3.9 1%"
            Some((v, extra)) => BoardRow { value: v.into(), mpn: String::new(), footprint: self.footprint.clone(), qty: 0.0 }.identify().1 + ", " + extra,
            None => name,
        };
        (name.clone(), name)
    }
}

#[derive(Deserialize)]
struct CutRow {
    profile: String,
    length_mm: f64,
    quantity: f64,
    r#where: String,
}

#[derive(Deserialize)]
struct HardwareRow {
    part: String,
    quantity: f64,
    pounds_each: f64,
}

fn table<T: serde::de::DeserializeOwned>(file: &Path) -> Res<Vec<T>> {
    let bad = |e: csv::Error| format!("{}: {e}", file.display());
    csv::Reader::from_path(file).map_err(bad)?.deserialize().collect::<Result<_, _>>().map_err(bad)
}

// ------------------------------------------------------------------ Markdown

/// The lines under a heading, up to the next one.
fn section(repo: &Path, from: &str) -> Res<Vec<String>> {
    let (file, heading) = from.split_once('#').ok_or_else(|| format!("`{from}` has no heading."))?;
    let text = std::fs::read_to_string(repo.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let title = |l: &str| l.starts_with('#').then(|| l.trim_start_matches('#').trim().to_string());
    let mut lines = text.lines().skip_while(|l| title(l).as_deref() != Some(heading));
    lines.next().ok_or_else(|| format!("{file} has no heading `{heading}`."))?;
    Ok(lines.take_while(|l| title(l).is_none()).map(String::from).collect())
}

fn numbered(lines: &[String]) -> Res<Vec<String>> {
    let found: Vec<_> =
        lines.iter().filter_map(|l| l.split_once(". ").filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).map(|(_, text)| plain(text)).collect();
    if found.is_empty() { Err("no numbered list there.".into()) } else { Ok(found) }
}

/// Without links and bold.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('[') {
        match after.split_once("](").and_then(|(label, tail)| Some((label, tail.split_once(')')?.1))) {
            Some((label, tail)) => {
                out += before;
                out += label;
                rest = tail;
            }
            None => break,
        }
    }
    (out + rest).replace("**", "").trim().to_string()
}

fn bought_parts(lines: &[String], plan: &Plan) -> Res<Vec<(String, f64)>> {
    let mut rows = lines.iter().skip_while(|l| !l.starts_with("| Bought part")).skip(2).take_while(|l| l.starts_with('|')).peekable();
    rows.peek().ok_or("no table of bought parts there.")?;
    let mut found = Vec::new();
    for row in rows {
        let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        let [name, qty] = cells[..] else { return Err(format!("can't read `{row}`.")) };
        if let Some(parts) = plan.split.get(name) {
            found.extend(parts.iter().map(|(k, q)| (k.clone(), *q)));
            continue;
        }
        let qty: f64 = qty.parse().map_err(|_| format!("`{qty}` isn't a number of `{name}`."))?;
        found.push(match plan.alias.get(name) {
            Some((k, each)) => (k.clone(), qty * each),
            None => (name.into(), qty),
        });
    }
    Ok(found)
}

// ------------------------------------------------------------------ 3MF

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    let found = e.attributes().with_checks(false).flatten().find(|a| a.key.local_name().as_ref() == name)?;
    Some(found.normalized_value(XmlVersion::Implicit1_0).ok()?.into_owned())
}

#[derive(Default)]
struct Object {
    colour: Option<String>,
    points: Vec<[f64; 3]>,
    volume: f64,
    parts: Vec<String>,
}

/// Volume of each colour in a print file, in mm³. The objects are taken as solid.
fn volumes(file: &Path) -> Res<Vec<(String, f64)>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let name = zip.file_names().flatten().find(|n| n.ends_with(".model")).map(String::from).ok_or("no model in it.")?;
    let mut xml = String::new();
    zip.by_name(&name).map_err(|e| e.to_string())?.read_to_string(&mut xml).map_err(|e| e.to_string())?;
    volumes_in(&xml)
}

fn volumes_in(xml: &str) -> Res<Vec<(String, f64)>> {
    let mut colours: Vec<String> = Vec::new();
    let mut objects: HashMap<String, Object> = HashMap::new();
    let mut built: Vec<String> = Vec::new();
    let mut open: Option<(String, Object)> = None;
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) | Event::Empty(e) => match (e.local_name().as_ref(), &mut open) {
                ("model", _) if attr(&e, "unit").is_some_and(|u| u != "millimeter") => return Err("it isn't in millimetres.".into()),
                ("base", _) => colours.push(attr(&e, "name").ok_or("a colour has no name.")?),
                ("object", _) => {
                    let colour = attr(&e, "pindex").and_then(|i| i.parse::<usize>().ok()).and_then(|i| colours.get(i).cloned());
                    open = Some((attr(&e, "id").ok_or("an object has no id.")?, Object { colour, ..Default::default() }));
                }
                ("component", Some((_, o))) => o.parts.push(attr(&e, "objectid").ok_or("a component has no object.")?),
                ("item", _) => built.push(attr(&e, "objectid").ok_or("an item has no object.")?),
                (kind @ ("vertex" | "triangle"), Some((_, o))) => {
                    let mut v = [f64::NAN; 3];
                    for a in e.attributes().with_checks(false).flatten() {
                        let k = match a.key.local_name().as_ref() {
                            "x" | "v1" => 0,
                            "y" | "v2" => 1,
                            "z" | "v3" => 2,
                            _ => continue,
                        };
                        v[k] = a.value.trim().parse().map_err(|_| format!("bad number `{}`.", a.value))?;
                    }
                    if kind == "vertex" {
                        o.points.push(v);
                    } else {
                        let p = |i: f64| o.points.get(i as usize).copied().ok_or("a triangle has no such corner.");
                        let (a, b, c) = (p(v[0])?, p(v[1])?, p(v[2])?);
                        o.volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
                    }
                }
                _ => {}
            },
            Event::End(e) if e.local_name().as_ref() == "object" => {
                let (id, mut o) = open.take().ok_or("an object ends twice.")?;
                o.points = Vec::new();
                objects.insert(id, o);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut found: IndexMap<String, f64> = IndexMap::new();
    let mut left = built;
    while let Some(id) = left.pop() {
        let o = objects.get(&id).ok_or_else(|| format!("no object {id}."))?;
        if o.volume != 0.0 {
            *found.entry(o.colour.clone().ok_or_else(|| format!("object {id} has no colour."))?).or_default() += o.volume;
        }
        left.extend(o.parts.iter().cloned());
    }
    if found.is_empty() || found.values().any(|v| !(v.is_finite() && *v > 0.0)) {
        return Err("an object in it is empty or inside out.".into());
    }
    found.sort_keys();
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(value: &str, mpn: &str, footprint: &str) -> BoardRow {
        BoardRow { value: value.into(), mpn: mpn.into(), footprint: footprint.into(), qty: 1.0 }
    }

    #[test]
    fn parts_without_a_number_go_by_value_and_size() {
        let name = |v, f| row(v, "", f).identify().1;
        assert_eq!(name("330", "Resistor_SMD:R_0603_1608Metric"), "Resistor: 330 Ω, 0603");
        assert_eq!(name("5.1k", "Resistor_SMD:R_0603_1608Metric"), "Resistor: 5.1 kΩ, 0603");
        assert_eq!(name("3.9 1%", "Resistor_SMD:R_0805_2012Metric"), "Resistor: 3.9 Ω, 0805, 1%");
        assert_eq!(name("100n", "Capacitor_SMD:C_0402_1005Metric"), "Capacitor: 100 nF, 0402");
        assert_eq!(name("4.7u 50V", "Capacitor_SMD:C_1206_3216Metric"), "Capacitor: 4.7 µF, 1206, 50V");
        assert_eq!(name("DISC", "Connector_JST:JST_GH_BM03B-GHS-TBT_1x03-1MP_P1.25mm_Vertical"), "Connector: JST BM03B-GHS-TBT");
    }

    #[test]
    fn names_of_parts_are_read_from_a_step_file() {
        let step = "#1=PRODUCT('wheel black','',$,(#2));\n#3 = PRODUCT('knob A/B white','x','',(#2));#4=PRODUCT_CONTEXT('',#5,'mechanical');";
        assert_eq!(products(step), ["wheel black", "knob A/B white"]);
    }

    #[test]
    fn a_part_number_wins_over_what_the_part_is_for() {
        assert_eq!(row("NAV", "SKPMAME010", "CJ4:SW").identify().0, row("ESC", "SKPMAME010", "CJ4:SW2").identify().0);
    }

    #[test]
    fn steps_lose_their_links_and_bold() {
        assert_eq!(plain("Fit the [wheel](../x/#y), then **check [it](z)**."), "Fit the wheel, then check it.");
        assert_eq!(plain("Array [3] stays"), "Array [3] stays");
        let lines = ["intro. Not a step", "1. One", "12. Twelve", ""].map(String::from);
        assert_eq!(numbered(&lines).unwrap(), ["One", "Twelve"]);
    }

    #[test]
    fn volume_counts_each_copy_in_its_colour() {
        // A right-angled corner of a cube, 6 mm on each edge: 36 mm³. Object 2 holds two of them.
        let xml = r#"<model unit="millimeter"><resources><basematerials id="1"><base name="grey"/><base name="black"/></basematerials>
            <object id="1" pid="1" pindex="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="6" y="0" z="0"/><vertex x="0" y="6" z="0"/><vertex x="0" y="0" z="6"/></vertices>
            <triangles><triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/><triangle v1="0" v2="3" v3="2"/><triangle v1="1" v2="2" v3="3"/></triangles></mesh></object>
            <object id="2"><components><component objectid="1"/><component objectid="1"/></components></object></resources><build><item objectid="2"/></build></model>"#;
        let found = volumes_in(xml).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "black");
        assert!((found[0].1 - 72.0).abs() < 1e-9);
    }
}

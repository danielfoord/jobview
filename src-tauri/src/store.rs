//! Every change to a project, and whether it is allowed. What the files come to is worked out in the library, in
//! `project/src/state.rs`.
//!
//! Nothing is kept in memory. Each look reads the files, and each change reads them again behind a lock, so that the
//! window, `jobview mcp` and an editor can all be at work on the same project.

use crate::project::{self, Folder, Kind, ModelFile, Order, Part, Progress, Project, Purchase, Search, Step, ids, is_date, order_key};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod edit;
pub use edit::{Edit, find_order, find_part};
mod sources;
use crate::project::{CORRECT_IT, NEAR, state};
pub use crate::project::{Cost, ItemView, Line, ModelView, Money, OrderView, POUNDS, Problem, Source, Sourcing, State, Status, Wait, quoted};
pub use sources::Quote;

type Res<T> = Result<T, String>;

pub struct Store {
    folder: Folder,
    /// Where JobView keeps what is of this computer: its settings and locks.
    data: PathBuf,
}

/// What a change did, or would do.
#[derive(Debug, Serialize)]
pub struct Done {
    pub state: State,
    /// Each part of it in plain words.
    pub says: Vec<String>,
    /// What it brings that is worth a second look.
    pub doubts: Vec<String>,
}

/// What the page wants to see the circuit board of.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum BoardOf {
    Model { item: String, n: usize },
    Order { order: String },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Start {
        order: String,
    },
    Finish {
        order: String,
    },
    /// Back to not started. Its parts are free again.
    Reopen {
        order: String,
    },
    Step {
        order: String,
        step: String,
        done: bool,
    },
    /// Of the source it is bought from, in pounds. No price means unknown.
    Price {
        item: String,
        price: Option<f64>,
        supplier: String,
        url: String,
    },
    /// Changes one of a part's sources, or adds one if there is no id.
    Source {
        item: String,
        id: Option<i64>,
        quote: Quote,
        /// Puts it before the others.
        #[serde(default)]
        first: bool,
    },
    RemoveSource {
        item: String,
        id: i64,
    },
    /// Buys it from this one: puts it before its other sources.
    PreferSource {
        item: String,
        id: i64,
    },
    /// The user looked for it and found nothing. No note takes that back.
    Searched {
        item: String,
        note: Option<String>,
    },
    /// All of them, or none if one is refused.
    Buy {
        lines: Vec<Bought>,
        date: String,
        arrived: bool,
    },
    Arrive {
        ids: Vec<i64>,
        date: String,
    },
    /// Takes a purchase entered by mistake off the list.
    Unbuy {
        id: i64,
    },
    /// Copies a model file into the project.
    AddModel {
        item: String,
        path: String,
    },
    RemoveModel {
        id: i64,
    },
    /// Changes the list itself. All of them, or none if one is refused.
    Edit {
        edits: Vec<Edit>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bought {
    pub item: String,
    pub packs: f64,
    /// For all the packs together. None means unknown.
    pub paid: Option<f64>,
    pub supplier: String,
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

impl Store {
    /// `data`: the folder with what JobView keeps of its own.
    pub fn open(folder: &Path, data: &Path) -> Res<Self> {
        let folder = Folder(folder.into());
        if !folder.is_project() {
            return Err(format!("There is no {} in {}, so it isn't a JobView project.", project::MAIN, folder.0.display()));
        }
        Ok(Self { folder, data: data.into() })
    }

    /// A new project in a folder that is new or empty.
    pub fn create(folder: &Path, data: &Path, project: &Project) -> Res<Self> {
        Folder(folder.into()).create(project)?;
        Self::open(folder, data)
    }

    /// One with nothing in it yet but the thing that is to be made.
    pub fn start(folder: &Path, data: &Path, name: &str, stages: &[String]) -> Res<Self> {
        let name = edit::filled(name, "The name")?;
        let mut all: Vec<String> = Vec::new();
        for s in stages.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            if all.iter().any(|x| x.eq_ignore_ascii_case(s)) {
                return Err(format!("The stage “{s}” is there twice."));
            }
            all.push(s.into());
        }
        let last = all.last().ok_or("A project needs at least one stage.")?.clone();
        let root = Part { key: project::new_key(&name, &HashSet::new()), name: name.clone(), made: true, category: last, pack: 1.0, ..Default::default() };
        let about = project::About { name, root: root.key.clone(), stages: all, ..Default::default() };
        Self::create(folder, data, &Project { about, parts: vec![root], ..Default::default() })
    }

    pub fn path(&self) -> &Path {
        &self.folder.0
    }

    /// Other once somebody, such as `jobview mcp` or an editor, has changed the project.
    pub fn version(&self) -> i64 {
        self.folder.stamp()
    }

    pub fn state(&self) -> Res<State> {
        Ok(self.view(&self.folder.read()?.0))
    }

    fn view(&self, project: &Project) -> State {
        state(project, self.path())
    }

    /// The file of an item's model, by its place in the list.
    pub fn model(&self, item: &str, n: usize) -> Res<ModelView> {
        let state = self.state()?;
        let found = state.items.into_iter().find(|i| i.item.key == item).and_then(|i| i.models.into_iter().nth(n));
        found.filter(|m| m.path.is_some()).ok_or_else(|| "That model file isn't there.".into())
    }

    /// The KiCad file of an item's model, by its place in the list, or that of a works order.
    pub fn board(&self, of: &BoardOf) -> Res<String> {
        let state = self.state()?;
        let found = match of {
            BoardOf::Model { item, n } => state.items.into_iter().find(|i| i.item.key == *item).and_then(|i| i.models.into_iter().nth(*n)).and_then(|m| m.board),
            BoardOf::Order { order } => state.orders.into_iter().find(|o| o.order.key == *order).and_then(|o| o.board),
        };
        found.ok_or_else(|| "That circuit board isn't there.".into())
    }

    /// The one way to write. All of it or nothing.
    pub fn change(&mut self, change: Change) -> Res<State> {
        self.make(change, false).map(|done| done.state)
    }

    /// As `change`, but tells what it did too. A preview is the same up to the end, and then leaves everything as it was.
    pub fn make(&mut self, change: Change, preview: bool) -> Res<Done> {
        let _lock = if preview { None } else { Some(project::lock(&self.data, self.path())?) };
        let (was, texts) = self.folder.read()?;
        let before = self.view(&was);
        let mut to = was.clone();
        let edited = matches!(change, Change::Edit { .. });
        let says = match change {
            Change::Edit { edits } => edit::apply_all(&mut to, &before, edits, |p| self.view(p))?,
            change => {
                apply(&mut to, &before, change)?;
                vec![]
            }
        };
        let mut after = self.view(&to);
        // Nothing may be used that isn't there, whichever way the change went about it.
        let free: HashMap<_, _> = before.items.iter().map(|i| (&i.item.key, i.free)).collect();
        if let Some(i) = after.items.iter().find(|i| i.free < -NEAR && i.free < free.get(&i.item.key).copied().unwrap_or(0.0) - NEAR) {
            return Err(format!("Can't undo that: {} is already used in another order.", i.item.name));
        }
        let doubts = if edited { edit::judge(&before, &after)? } else { vec![] };
        if !preview {
            self.folder.write(&was, &to, &texts)?;
            after = self.state()?;
        }
        Ok(Done { state: after, says, doubts })
    }
}

/// Whether what the user asks for can be found in the list as it is now.
fn apply(p: &mut Project, now: &State, change: Change) -> Res<()> {
    let order = |key: &str| now.orders.iter().find(|o| o.order.key == key).ok_or("There is no such works order.");
    let bought = |key: &str| now.items.iter().find(|i| i.item.key == key && !i.item.made).map(|i| i.item.key.clone()).ok_or("There is no such bought part.");
    match change {
        Change::Start { order: key } => {
            if order(&key)?.status != Status::Ready {
                return Err("It isn't ready to start.".into());
            }
            let o = edit::order_mut(p, &key)?;
            (o.status, o.started_on, o.done_on) = (Some(Progress::Started), Some(today()), None);
        }
        Change::Finish { order: key } => {
            let o = order(&key)?;
            if o.status != Status::Started {
                return Err("It hasn't been started.".into());
            }
            if o.order.steps.iter().any(|s| !s.done) {
                return Err("Tick every step first.".into());
            }
            let o = edit::order_mut(p, &key)?;
            (o.status, o.done_on) = (Some(Progress::Done), Some(today()));
        }
        Change::Reopen { order: key } => {
            let o = order(&key)?;
            if !matches!(o.status, Status::Started | Status::Done) {
                return Err("It hasn't been started.".into());
            }
            if let Some(later) = now.orders.iter().find(|l| matches!(l.status, Status::Started | Status::Done) && l.order.after.contains(&key)) {
                return Err(format!("Can't undo that: WO-{:03} came after it and has been started.", later.number));
            }
            let o = edit::order_mut(p, &key)?;
            (o.status, o.started_on, o.done_on) = (None, None, None);
        }
        Change::Step { order: key, step, done } => {
            if order(&key)?.status != Status::Started {
                return Err("Start the order first.".into());
            }
            edit::order_mut(p, &key)?.steps.iter_mut().find(|s| s.text == step).ok_or("There is no such step.")?.done = done;
        }
        Change::Price { item, price, supplier, url } => {
            let part = edit::part_mut(p, &bought(&item)?)?;
            let first = ids("source", &part.sources).first().copied();
            sources::save(part, first, Quote { shop: supplier, url, price, currency: POUNDS.into() }, false)?;
        }
        Change::Source { item, id, quote, first } => sources::save(edit::part_mut(p, &bought(&item)?)?, id, quote, first)?,
        Change::RemoveSource { item, id } => sources::take_off(edit::part_mut(p, &bought(&item)?)?, id)?,
        Change::PreferSource { item, id } => sources::prefer(edit::part_mut(p, &bought(&item)?)?, id)?,
        Change::Searched { item, note } => sources::searched(edit::part_mut(p, &bought(&item)?)?, note)?,
        Change::Buy { lines, date, arrived } => {
            if lines.is_empty() {
                return Err("What did you buy?".into());
            }
            let date = day(date)?;
            for l in lines {
                let item = edit::part_mut(p, &bought(&l.item)?)?;
                if !(l.packs.is_finite() && l.packs > 0.0) {
                    return Err(format!("How many did you buy of {}?", item.name));
                }
                let qty = l.packs * item.pack;
                let (paid, supplier) = (amount(l.paid)?, l.supplier.trim().to_string());
                p.purchases.push(Purchase { id: 0, item: l.item, qty, paid, supplier, ordered_on: date.clone(), arrived_on: arrived.then(|| date.clone()) });
            }
        }
        Change::Arrive { ids: which, date } => {
            let date = day(date)?;
            let all = ids("purchase", &p.purchases);
            for id in which {
                let at = all.iter().position(|x| *x == id).filter(|n| p.purchases[*n].arrived_on.is_none()).ok_or("That purchase isn't on its way.")?;
                p.purchases[at].arrived_on = Some(date.clone());
            }
        }
        Change::Unbuy { id } => {
            let at = ids("purchase", &p.purchases).iter().position(|x| *x == id).ok_or("There is no such purchase.")?;
            p.purchases.remove(at);
        }
        Change::AddModel { item, path } => _ = edit::add_model(p, now.items.iter().find(|i| i.item.key == item).ok_or("There is no such part.")?, &path)?,
        Change::RemoveModel { id } => {
            let of = |i: &&ItemView| i.models.iter().any(|m| m.id == Some(id));
            edit::drop_model(p, now.items.iter().find(of).ok_or("There is no such model file.")?, Some(edit::ModelRef::Id(id)))?;
        }
        Change::Edit { .. } => unreachable!("see make"),
    }
    Ok(())
}

fn amount(v: Option<f64>) -> Res<Option<f64>> {
    if v.is_none_or(|v| v.is_finite() && v >= 0.0) { Ok(v) } else { Err("That isn't an amount of money.".into()) }
}

fn day(text: String) -> Res<String> {
    if is_date(&text) { Ok(text) } else { Err("That isn't a date.".into()) }
}

// ------------------------------------------------------------------ spreadsheets

pub fn export(state: &State, what: &str) -> Res<String> {
    let mut out = csv::Writer::from_writer(vec![]);
    let bad = |e: csv::Error| e.to_string();
    let money = |v: f64| format!("{v:.2}");
    let number = |key: &str| state.orders.iter().find(|o| o.order.key == key).map(|o| format!("WO-{:03}", o.number)).unwrap_or_default();
    let names: HashMap<&str, &ItemView> = state.items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    match what {
        "buying" => {
            out.write_record([
                "Part",
                "Part number",
                "Category",
                "Needed",
                "Unit",
                "Bought",
                "Arrived",
                "Packs to buy",
                "Pack size",
                "Price a pack",
                "Cost",
                "Supplier",
                "Link",
                "Price date",
                "Wait for",
                "Comments",
                "Source",
                "Price in another currency",
                "Other sources",
            ])
            .map_err(bad)?;
            for v in state.items.iter().filter(|v| !v.item.made) {
                let i = &v.item;
                let price = v.price.map(|p| if p < 1.0 { format!("{p:.4}") } else { money(p) }).unwrap_or_default();
                out.write_record([
                    &i.name,
                    &i.mpn,
                    &i.category,
                    &v.needed.to_string(),
                    &i.unit,
                    &v.bought.to_string(),
                    &v.arrived.to_string(),
                    &v.packs_to_buy.to_string(),
                    &i.pack.to_string(),
                    &price,
                    &v.price.map(|p| money(p * v.packs_to_buy)).unwrap_or_default(),
                    &v.supplier,
                    &v.url,
                    &v.price_date,
                    &i.gate.as_deref().filter(|_| !v.released).map(number).unwrap_or_default(),
                    &i.comments,
                    &v.sourcing_text(),
                    &v.sources.first().filter(|s| s.currency != POUNDS).and_then(|s| s.price.map(|p| quoted(p, &s.currency))).unwrap_or_default(),
                    &v.sources.iter().skip(1).map(Source::to_string).collect::<Vec<_>>().join("; "),
                ])
                .map_err(bad)?;
            }
        }
        "bom" => {
            out.write_record([
                "Level",
                "Part",
                "Part number",
                "Quantity",
                "In all",
                "Unit",
                "Known cost of one",
                "Parts without a price",
                "Priced in another currency",
                "Not designed yet",
            ])
            .map_err(bad)?;
            let mut stack: Vec<(usize, &str, f64, f64)> = state.items.iter().rev().filter(|i| i.item.trial).map(|i| (0, i.item.key.as_str(), 1.0, 1.0)).collect();
            stack.push((0, &state.root, 1.0, 1.0));
            while let Some((level, key, qty, all)) = stack.pop() {
                let Some(v) = names.get(key) else {
                    let text = format!("{key} (not in the parts list)");
                    out.write_record([&level.to_string(), &text, "", &qty.to_string(), &all.to_string(), "", "", "1", "0", "0"]).map_err(bad)?;
                    continue;
                };
                out.write_record([
                    level.to_string(),
                    v.item.name.clone(),
                    v.item.mpn.clone(),
                    qty.to_string(),
                    all.to_string(),
                    v.item.unit.clone(),
                    format!("{:.4}", v.cost.known),
                    v.cost.unpriced.to_string(),
                    v.cost.foreign.to_string(),
                    v.cost.undesigned.to_string(),
                ])
                .map_err(bad)?;
                stack.extend(state.lines.iter().rev().filter(|l| l.parent == key).map(|l| (level + 1, l.child.as_str(), l.qty, all * l.qty)));
            }
        }
        "orders" => {
            out.write_record(["Number", "Works order", "Stage", "Quantity", "Status", "Waiting for", "Started", "Finished", "File", "Steps", "Comments", "Kind"]).map_err(bad)?;
            for o in &state.orders {
                let waits: Vec<_> = o
                    .waits
                    .iter()
                    .map(|w| match w {
                        Wait::Order { order } => number(order),
                        Wait::Hold { text } => text.clone(),
                        Wait::Part { item, short, .. } => format!("{short} × {}", names[item.as_str()].item.name),
                        Wait::Missing { key } => format!("{key} (not in the list)"),
                    })
                    .collect();
                let steps: Vec<_> = o.order.steps.iter().enumerate().map(|(n, s)| format!("{}. {}", n + 1, s.text)).collect();
                out.write_record([
                    format!("WO-{:03}", o.number),
                    o.order.name.clone(),
                    o.order.stage.clone(),
                    o.order.qty.to_string(),
                    format!("{:?}", o.status),
                    waits.join("; "),
                    o.order.started_on.clone().unwrap_or_default(),
                    o.order.done_on.clone().unwrap_or_default(),
                    o.order.source.clone(),
                    steps.join("\n"),
                    o.order.comments.clone(),
                    o.order.kind.map(|k| k.to_string()).unwrap_or_default(),
                ])
                .map_err(bad)?;
            }
        }
        _ => return Err(format!("There is no list `{what}`.")),
    }
    String::from_utf8(out.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) mod tests;

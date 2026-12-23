//! The rules: what the project's files come to, and every change to them.
//!
//! Nothing is kept in memory. Each look reads the files, and each change reads them again behind a lock, so that the
//! window, `jobview mcp` and an editor can all be at work on the same project.

use crate::boardview;
use crate::project::{self, Folder, ModelFile, Order, Part, Progress, Project, Purchase, Search, Step, digest, ids, is_date, order_key};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod edit;
pub use edit::{Edit, find_order, find_part};
mod sources;
pub use crate::project::{POUNDS, Source};
pub use sources::{Quote, Sourcing, quoted};

type Res<T> = Result<T, String>;
const NEAR: f64 = 1e-6;

pub struct Store {
    folder: Folder,
    /// Where JobView keeps what is of this computer: its settings and locks.
    data: PathBuf,
}

/// What goes into what: worked out from the works orders, never stored.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub parent: String,
    pub child: String,
    pub qty: f64,
}

#[derive(Debug, Serialize)]
pub struct State {
    pub name: String,
    pub root: String,
    /// The project's folder.
    pub project: String,
    /// Where the design's files are: the repository that the project is in.
    pub design: String,
    pub stages: Vec<String>,
    pub items: Vec<ItemView>,
    pub lines: Vec<Line>,
    pub orders: Vec<OrderView>,
    pub purchases: Vec<Purchase>,
    pub money: Money,
    /// Parts still to buy without a shop or a link.
    pub no_source: usize,
    /// What is wrong with the list. Everything else still works.
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub text: String,
    /// What to do about it.
    pub todo: String,
    /// The part or works order to look at, if it is there.
    pub item: Option<String>,
    pub order: Option<String>,
    /// Too few of something are made. Another change can still settle that, so it doesn't stop one.
    #[serde(skip)]
    pub short: bool,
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

#[derive(Debug, Clone, Default, Serialize)]
pub struct Money {
    pub spent: f64,
    /// Purchases recorded without what they cost.
    pub paid_unknown: usize,
    pub to_spend: f64,
    /// Parts still to buy that have no price.
    pub unpriced: usize,
    /// Parts still to buy with a price in another currency. That isn't in `to_spend`, and is never converted.
    pub foreign: usize,
    /// Orders without a finished design, so more may have to be bought.
    pub undesigned: usize,
    /// False if anything is missing from `spent` or `to_spend`: then it is only the least it can be.
    pub spent_complete: bool,
    pub to_spend_complete: bool,
}

#[derive(Debug, Serialize)]
pub struct ItemView {
    #[serde(flatten)]
    pub item: Part,
    /// In pounds, of the source it is bought from. None if unknown, or quoted in another currency.
    pub price: Option<f64>,
    pub price_date: String,
    pub supplier: String,
    pub url: String,
    /// By every order together. For what isn't used up, the most any one needs.
    pub needed: f64,
    pub bought: f64,
    pub arrived: f64,
    /// Here and not yet taken by an order.
    pub free: f64,
    pub packs_to_buy: f64,
    /// Its gate is finished, or it has none.
    pub released: bool,
    pub cost: Cost,
    /// The project's own first, then those of the design.
    pub models: Vec<ModelView>,
    /// Where it can be bought. The first is the one it is bought from.
    pub sources: Vec<Source>,
    /// None for what is made.
    pub sourcing: Option<Sourcing>,
    /// When somebody looked for it and found nothing.
    pub searched: Option<Search>,
    /// Still to be bought, and there is no shop and no link.
    pub no_source: bool,
}

impl ItemView {
    /// Its price is in another currency.
    pub fn is_foreign(&self) -> bool {
        self.price.is_none() && self.sources.first().is_some_and(|s| s.price.is_some())
    }
}

/// What the page wants to see the circuit board of.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum BoardOf {
    Model { item: String, n: usize },
    Order { order: String },
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelView {
    /// Of a file in the project.
    pub id: Option<i64>,
    /// The file's name, or its path in the design.
    pub name: String,
    pub parts: Vec<String>,
    /// None if it isn't there.
    pub path: Option<String>,
    /// Other when the file has changed.
    pub version: String,
    /// The KiCad file to open for it in BoardView: itself, or the board that a STEP file was exported from.
    pub board: Option<String>,
    /// It is a KiCad file, so there is no shape to show.
    pub flat: bool,
}

/// Of one. Bought parts count as the share of a pack that is used.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Cost {
    /// In pounds.
    pub known: f64,
    pub unpriced: usize,
    /// Priced in another currency, so not in `known`.
    pub foreign: usize,
    /// Things in it without a finished design. What they take isn't known yet.
    pub undesigned: usize,
}

#[derive(Debug, Serialize)]
pub struct OrderView {
    #[serde(flatten)]
    pub order: Order,
    pub number: i64,
    pub status: Status,
    pub waits: Vec<Wait>,
    /// Which of its parts are still to be bought and have no source. Nothing once it is started.
    pub no_source: Vec<String>,
    /// Its file of the design, if that is a KiCad file and is there.
    pub board: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Ready,
    Started,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Wait {
    Order {
        order: String,
    },
    Part {
        item: String,
        short: f64,
        coming: f64,
    },
    Hold {
        text: String,
    },
    /// A part or an order that isn't in the list.
    Missing {
        key: String,
    },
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

/// How many of each part go into one of each made part: what the works orders that make it take together, for each. A
/// roll that does for all of them is part of the thing. A tool isn't.
fn lines_of(p: &Project) -> Vec<Line> {
    let shared: HashSet<&str> = p.parts.iter().filter(|i| i.shared).map(|i| i.key.as_str()).collect();
    let mut all = Vec::new();
    for parent in &p.parts {
        let makers: Vec<_> = p.orders.iter().filter(|o| o.item.as_ref() == Some(&parent.key)).collect();
        let made: f64 = makers.iter().map(|o| o.qty).sum();
        let mut line = |child: &String, qty: f64| all.push(Line { parent: parent.key.clone(), child: child.clone(), qty });
        let mut seen = HashSet::new();
        for child in makers.iter().flat_map(|o| o.parts.keys()).filter(|c| seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.parts.get(child)).sum::<f64>() / made);
        }
        for child in makers.iter().flat_map(|o| o.needs.keys()).filter(|c| shared.contains(c.as_str()) && seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.needs.get(child)).copied().fold(0.0, f64::max));
        }
    }
    all
}

/// The order of work: by stage, and in a stage by number, but for what another one waits for, which comes before it.
fn in_order_of_work(p: &Project) -> Vec<&Order> {
    fn visit<'a>(o: &'a Order, by_key: &HashMap<&str, &'a Order>, seen: &mut HashSet<&'a str>, all: &mut Vec<&'a Order>) {
        if !seen.insert(&o.key) {
            return;
        }
        let mut first: Vec<_> = o.after.iter().filter_map(|a| by_key.get(a.as_str())).filter(|a| a.stage == o.stage).collect();
        first.sort_by_key(|a| project::number_of(&a.key));
        first.into_iter().for_each(|a| visit(a, by_key, seen, all));
        all.push(o);
    }
    let by_key: HashMap<&str, &Order> = p.orders.iter().map(|o| (o.key.as_str(), o)).collect();
    let (mut seen, mut all) = (HashSet::new(), Vec::new());
    p.orders.iter().for_each(|o| visit(o, &by_key, &mut seen, &mut all));
    all.sort_by_key(|o| p.about.stages.iter().position(|s| *s == o.stage));
    all
}

fn state(p: &Project, folder: &Path) -> State {
    let design = project::design(folder);
    let inside = std::fs::canonicalize(design).ok();
    let board = |file: &Path| boardview::board_of(file, inside.as_ref()?).map(|b| b.to_string_lossy().into_owned());
    let mut problems = Vec::new();
    let all_lines = lines_of(p);
    let mut purchases: Vec<Purchase> = p.purchases.iter().zip(ids("purchase", &p.purchases)).map(|(p, id)| Purchase { id, ..p.clone() }).collect();
    purchases.sort_by(|a, b| a.ordered_on.cmp(&b.ordered_on));
    let mut orders: Vec<_> = in_order_of_work(p)
        .into_iter()
        .map(|o| {
            let mut order = o.clone();
            let status = match order.status.take() {
                Some(Progress::Done) => Status::Done,
                Some(Progress::Started) => Status::Started,
                None => Status::Waiting,
            };
            let file = Some(design.join(&o.source)).filter(|f| boardview::is_kicad(f));
            OrderView { number: project::number_of(&o.key).unwrap_or_default(), order, status, waits: vec![], no_source: vec![], board: file.and_then(|f| board(&f)) }
        })
        .collect();

    let (mut used_up, mut most, mut taken, mut arrived, mut bought) = (HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new());
    let add = |m: &mut HashMap<String, f64>, k: &str, q: f64| *m.entry(k.to_string()).or_default() += q;
    for o in &orders {
        for (k, q) in &o.order.parts {
            add(&mut used_up, k, *q);
            if matches!(o.status, Status::Started | Status::Done) {
                add(&mut taken, k, *q);
            }
        }
        for (k, q) in &o.order.needs {
            let m: &mut f64 = most.entry(k.clone()).or_default();
            *m = m.max(*q);
        }
        if let (Some(i), Status::Done) = (&o.order.item, o.status) {
            add(&mut arrived, i, o.order.qty);
        }
    }
    for p in &purchases {
        add(&mut bought, &p.item, p.qty);
        if p.arrived_on.is_some() {
            add(&mut arrived, &p.item, p.qty);
        }
    }
    let of = |m: &HashMap<String, f64>, k: &str| m.get(k).copied().unwrap_or(0.0);

    let done: HashSet<String> = orders.iter().filter(|o| o.status == Status::Done).map(|o| o.order.key.clone()).collect();
    let mut items = Vec::new();
    for part in &p.parts {
        let mut item = part.clone();
        let (sources, sourcing, searched) = sources::of(&mut item);
        let own = p.models.get(&item.key).into_iter().flatten().map(|f| ModelView {
            id: Some(digest(&format!("model {} {} {}", item.key, f.name, f.version))),
            name: f.name.clone(),
            path: Some(f.path.to_string_lossy().into_owned()),
            version: f.version.clone(),
            ..Default::default()
        });
        let of_design = std::mem::take(&mut item.design_files).into_iter().map(|m| {
            let view = ModelView { name: m.file.clone(), parts: m.parts, ..Default::default() };
            // A link in the repository could lead out of it.
            let file = std::fs::canonicalize(design.join(&m.file)).ok().filter(|f| inside.as_ref().is_some_and(|i| f.starts_with(i)));
            seen(view, file.map(|_| design.join(&m.file)))
        });
        let models =
            own.chain(of_design).map(|m| ModelView { board: m.path.as_ref().and_then(|p| board(Path::new(p))), flat: boardview::is_kicad(Path::new(&m.name)), ..m }).collect();
        let k = item.key.as_str();
        let needed = of(&used_up, k).max(of(&most, k));
        let short = needed - of(&bought, k);
        let packs_to_buy = if item.made || short <= NEAR { 0.0 } else { (short / item.pack - NEAR).ceil() };
        let first = sources.first();
        items.push(ItemView {
            price: first.filter(|s| s.currency == POUNDS).and_then(|s| s.price),
            price_date: first.map(|s| s.checked_on.clone()).unwrap_or_default(),
            supplier: first.map(|s| s.shop.clone()).unwrap_or_default(),
            url: first.map(|s| s.url.clone()).unwrap_or_default(),
            needed,
            bought: of(&bought, k),
            arrived: of(&arrived, k),
            free: of(&arrived, k) - of(&taken, k),
            packs_to_buy,
            released: item.gate.as_ref().is_none_or(|g| done.contains(g)),
            cost: Cost::default(),
            models,
            no_source: packs_to_buy > 0.0 && matches!(sourcing, Some(Sourcing::NoShop | Sourcing::NothingFound)),
            sources,
            sourcing,
            searched,
            item,
        });
    }
    let held: HashSet<&str> = orders.iter().filter(|o| !o.order.hold.is_empty()).filter_map(|o| o.order.item.as_deref()).collect();
    let costs = costs(&items, &all_lines, &held);
    for i in &mut items {
        i.cost = costs[&i.item.key];
    }

    let by_key: HashMap<&str, &ItemView> = items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    let known: HashSet<String> = orders.iter().map(|o| o.order.key.clone()).collect();
    for o in orders.iter_mut().filter(|o| o.status == Status::Waiting) {
        let hold = (!o.order.hold.is_empty()).then(|| Wait::Hold { text: o.order.hold.clone() });
        let after =
            o.order.after.iter().filter(|a| !done.contains(*a)).map(|a| if known.contains(a) { Wait::Order { order: a.clone() } } else { Wait::Missing { key: a.clone() } });
        let gone = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| !by_key.contains_key(k.as_str())).map(|k| Wait::Missing { key: k.clone() });
        let short = |k: &String, q: f64, have: f64| {
            (have < q - NEAR).then(|| Wait::Part { item: k.clone(), short: q - have, coming: of(&bought, k) - if by_key[k.as_str()].item.made { 0.0 } else { of(&arrived, k) } })
        };
        // What isn't used up only has to have arrived once.
        let parts = o.order.parts.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.free));
        let needs = o.order.needs.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.arrived));
        o.no_source = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| by_key.get(k.as_str()).is_some_and(|i| i.no_source)).cloned().collect();
        o.waits = hold.into_iter().chain(after).chain(parts).chain(needs).chain(gone).collect();
        if o.waits.is_empty() {
            o.status = Status::Ready;
        }
    }

    let mut money =
        Money { spent: purchases.iter().filter_map(|p| p.paid).fold(0.0, |a, b| a + b), paid_unknown: purchases.iter().filter(|p| p.paid.is_none()).count(), ..Default::default() };
    for i in items.iter().filter(|i| i.packs_to_buy > 0.0) {
        match i.price {
            Some(p) => money.to_spend += p * i.packs_to_buy,
            None if i.is_foreign() => money.foreign += 1,
            None => money.unpriced += 1,
        }
    }
    money.undesigned = orders.iter().filter(|o| !o.order.hold.is_empty()).count();
    money.spent_complete = money.paid_unknown == 0;
    money.to_spend_complete = money.unpriced == 0 && money.foreign == 0 && money.undesigned == 0;

    let (lines, circles) = without_circles(all_lines);
    let list = List { items: by_key, orders: &orders, lines: &lines, purchases: &purchases, about: &p.about };
    problems.extend(list.missing());
    problems.extend(
        p.models.keys().filter(|k| !list.items.contains_key(k.as_str())).map(|k| Problem::new(format!("The folder models/{k} is for a part that isn't in the parts list."))),
    );
    problems.extend(circles.iter().map(|circle| list.part_of_itself(circle)));
    problems.extend(list.stuck());
    problems.extend(missing_models(&items, design));
    let no_source = items.iter().filter(|i| i.no_source).count();
    State {
        name: p.about.name.clone(),
        root: p.about.root.clone(),
        project: folder.to_string_lossy().into_owned(),
        design: design.to_string_lossy().into_owned(),
        stages: p.about.stages.clone(),
        items,
        lines,
        orders,
        purchases,
        money,
        no_source,
        problems,
    }
}

// ------------------------------------------------------------------ what is wrong with the list

const CORRECT_IT: &str = "Correct the list, or go back to an earlier version of the file with git.";

impl Problem {
    fn new(text: String) -> Self {
        Self { text, todo: CORRECT_IT.into(), item: None, order: None, short: false }
    }
}

impl OrderView {
    /// `WO-012 Frame`
    pub fn title(&self) -> String {
        format!("WO-{:03} {}", self.number, self.order.name)
    }
}

/// Leaves out the lines that would make a part a part of itself, so that whoever follows the lines gets to an end.
/// Also gives the way round of each.
fn without_circles(lines: Vec<Line>) -> (Vec<Line>, Vec<Vec<String>>) {
    fn visit(key: &str, lines: &[Line], under: &HashMap<&str, Vec<usize>>, path: &mut Vec<String>, seen: &mut HashSet<String>, bad: &mut Vec<(usize, Vec<String>)>) {
        path.push(key.into());
        for &n in under.get(key).into_iter().flatten() {
            let child = &lines[n].child;
            if let Some(from) = path.iter().position(|p| p == child) {
                bad.push((n, path[from..].iter().chain([child]).cloned().collect()));
            } else if !seen.contains(child) {
                visit(child, lines, under, path, seen, bad);
            }
        }
        path.pop();
        seen.insert(key.into());
    }
    let mut under: HashMap<&str, Vec<usize>> = HashMap::new();
    for (n, l) in lines.iter().enumerate() {
        under.entry(&l.parent).or_default().push(n);
    }
    let (mut seen, mut bad) = (HashSet::new(), Vec::new());
    for l in &lines {
        if !seen.contains(&l.parent) {
            visit(&l.parent, &lines, &under, &mut Vec::new(), &mut seen, &mut bad);
        }
    }
    let out: HashSet<usize> = bad.iter().map(|(n, _)| *n).collect();
    let circles = bad.into_iter().map(|(_, circle)| circle).collect();
    (lines.into_iter().enumerate().filter(|(n, _)| !out.contains(n)).map(|(_, l)| l).collect(), circles)
}

struct List<'a> {
    items: HashMap<&'a str, &'a ItemView>,
    orders: &'a [OrderView],
    lines: &'a [Line],
    purchases: &'a [Purchase],
    about: &'a project::About,
}

impl List<'_> {
    fn item(&self, key: &str) -> String {
        self.items.get(key).map_or(format!("`{key}`"), |i| i.item.name.clone())
    }

    /// What is referred to and isn't there.
    fn missing(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        let gone = |key: &str| !self.items.contains_key(key);
        let about = |key: &str| self.items.get(key).map(|i| i.item.key.clone());
        if gone(&self.about.root) {
            all.push(Problem::new(format!("The whole build, `{}`, isn't in the parts list.", self.about.root)));
        }
        for l in self.lines {
            if gone(&l.child) {
                all.push(Problem { item: about(&l.parent), ..Problem::new(format!("{} contains `{}`, which isn't in the parts list.", self.item(&l.parent), l.child)) });
            }
            if gone(&l.parent) {
                all.push(Problem { item: about(&l.child), ..Problem::new(format!("{} goes into `{}`, which isn't in the parts list.", self.item(&l.child), l.parent)) });
            }
        }
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        for o in self.orders {
            let about = |text: String| Problem { order: Some(o.order.key.clone()), ..Problem::new(text) };
            for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| gone(k)) {
                all.push(about(format!("{} needs `{k}`, which isn't in the parts list.", o.title())));
            }
            if let Some(k) = o.order.item.as_ref().filter(|k| gone(k)) {
                all.push(about(format!("{} makes `{k}`, which isn't in the parts list.", o.title())));
            }
            let retired = |k: &&String| self.items.get(k.as_str()).is_some_and(|i| i.item.retired);
            if !matches!(o.status, Status::Started | Status::Done) {
                for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(retired) {
                    all.push(about(format!("{} takes {}, which is retired.", o.title(), self.item(k))));
                }
            }
            if !self.about.stages.contains(&o.order.stage) {
                all.push(about(format!("{} is in the stage “{}”, which isn't one of the project's.", o.title(), o.order.stage)));
            }
            for k in o.order.after.iter().filter(|k| !known.contains(k.as_str())) {
                all.push(about(format!("{} waits for the works order `{k}`, which isn't there.", o.title())));
            }
        }
        for i in self.items.values().filter(|i| i.item.gate.as_deref().is_some_and(|g| !known.contains(g))) {
            let gate = i.item.gate.as_deref().unwrap_or_default();
            all.push(Problem { item: Some(i.item.key.clone()), ..Problem::new(format!("{} can only be bought after the works order `{gate}`, which isn't there.", i.item.name)) });
        }
        let bought: std::collections::BTreeSet<&str> = self.purchases.iter().map(|p| p.item.as_str()).filter(|k| gone(k)).collect();
        all.extend(bought.iter().map(|k| Problem::new(format!("You bought `{k}`, which isn't in the parts list."))));
        // From here on in the same order each time.
        all.sort_by(|a, b| (&a.order, &a.item, &a.text).cmp(&(&b.order, &b.item, &b.text)));
        all
    }

    fn part_of_itself(&self, circle: &[String]) -> Problem {
        let way: Vec<_> = circle.iter().map(|k| self.item(k)).collect();
        let text = format!("{} is part of itself: {}. The last step is left out, so its cost is too low.", way[0], way.join(" ▸ "));
        Problem { item: circle.first().filter(|k| self.items.contains_key(k.as_str())).cloned(), ..Problem::new(text) }
    }

    /// Orders that can never start, even with everything bought: they wait for each other, or too little is made.
    /// Does them one after the other. When that stops, names what is in the way and goes on as if it weren't.
    fn stuck(&self) -> Vec<Problem> {
        let begun = |o: &&OrderView| matches!(o.status, Status::Started | Status::Done);
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        let mut done: HashSet<&str> = self.orders.iter().filter(begun).map(|o| o.order.key.as_str()).collect();
        let mut left: Vec<&OrderView> = self.orders.iter().filter(|o| !begun(o)).collect();
        // What is free now, and what was ever there: things that aren't used up only have to have been made.
        let made = || self.items.values().filter(|i| i.item.made).map(|i| i.item.key.as_str());
        let mut stock: HashMap<&str, f64> = made().map(|k| (k, self.items[k].free)).collect();
        let mut ever: HashMap<&str, f64> = made().map(|k| (k, self.items[k].arrived)).collect();
        fn finish<'a>(o: &'a OrderView, stock: &mut HashMap<&'a str, f64>, ever: &mut HashMap<&'a str, f64>) {
            for all in [stock, ever] {
                *all.entry(o.order.item.as_deref().unwrap_or_default()).or_default() += o.order.qty;
            }
        }
        for o in self.orders.iter().filter(|o| o.status == Status::Started) {
            finish(o, &mut stock, &mut ever);
        }
        let mut all = Vec::new();
        loop {
            // The orders that one waits for, and the parts of which too few are made.
            let blocked = |o: &OrderView, left: &[&OrderView], done: &HashSet<&str>, stock: &HashMap<&str, f64>, ever: &HashMap<&str, f64>| {
                let open = |k: &str| known.contains(k) && !done.contains(k);
                let mut by: Vec<String> = o.order.after.iter().filter(|a| open(a)).cloned().collect();
                let mut short = Vec::new();
                for (k, q, have) in o.order.parts.iter().map(|(k, q)| (k, q, stock)).chain(o.order.needs.iter().map(|(k, q)| (k, q, ever))) {
                    let Some(i) = self.items.get(k.as_str()) else { continue };
                    let have = have.get(k.as_str()).copied().unwrap_or(0.0);
                    if !i.item.made {
                        by.extend(i.item.gate.iter().filter(|g| open(g)).cloned());
                    } else if have < q - NEAR {
                        let makers: Vec<_> = left.iter().filter(|m| m.order.item.as_ref() == Some(k)).map(|m| m.order.key.clone()).collect();
                        if makers.is_empty() {
                            short.push((k.clone(), *q, have));
                        }
                        by.extend(makers);
                    }
                }
                (by, short)
            };
            let before = left.len();
            let mut at = 0;
            while let Some(&o) = left.get(at) {
                let (by, short) = blocked(o, &left, &done, &stock, &ever);
                if !by.is_empty() || !short.is_empty() {
                    at += 1;
                    continue;
                }
                for (k, q) in &o.order.parts {
                    stock.entry(k).and_modify(|s| *s -= q);
                }
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.remove(at);
            }
            let Some(&first) = left.first() else { return all };
            if left.len() < before {
                continue;
            }
            let mut path = vec![first];
            let through = loop {
                let last = path[path.len() - 1];
                let (by, short) = blocked(last, &left, &done, &stock, &ever);
                let next = by.first().and_then(|k| left.iter().find(|o| o.order.key == *k));
                let Some(&next) = next else {
                    let text = short.iter().map(|(k, q, have)| format!("{q} of {}, but the works orders leave {}", self.item(k), have.max(0.0))).collect::<Vec<_>>().join("; ");
                    all.push(Problem { order: Some(last.order.key.clone()), short: true, ..Problem::new(format!("{} can never start: it needs {text}.", last.title())) });
                    break vec![last];
                };
                if let Some(from) = path.iter().position(|o| o.order.key == next.order.key) {
                    let names: Vec<_> = path[from..].iter().chain([&next]).map(|o| o.title()).collect();
                    all.push(Problem {
                        order: Some(next.order.key.clone()),
                        ..Problem::new(format!("These works orders wait for each other, so none can start: {}.", names.join(" ▸ ")))
                    });
                    break path[from..].to_vec();
                }
                path.push(next);
            };
            for o in through {
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.retain(|l| l.order.key != o.order.key);
            }
        }
    }
}

/// A few are named one by one. If it is more, the project is probably not where its design is.
fn missing_models(items: &[ItemView], design: &Path) -> Vec<Problem> {
    let todo = format!("Files of the design are looked for in {}. Bring them there, or take them off their parts.", design.display());
    let gone: Vec<_> = items.iter().flat_map(|i| i.models.iter().filter(|m| m.path.is_none()).map(move |m| (i, m))).collect();
    if let [(_, first), .., (_, last)] = &gone[..]
        && gone.len() > 5
    {
        return vec![Problem { todo, ..Problem::new(format!("{} model files aren't there, from {} to {}.", gone.len(), first.name, last.name)) }];
    }
    let one = |(i, m): &(&ItemView, &ModelView)| Problem {
        todo: todo.clone(),
        item: Some(i.item.key.clone()),
        ..Problem::new(format!("The model file {} of {} isn't there.", m.name, i.item.name))
    };
    gone.iter().map(one).collect()
}

/// Fills in where a model's file is, if it is there.
fn seen(view: ModelView, file: Option<PathBuf>) -> ModelView {
    let Some((file, meta)) = file.and_then(|f| std::fs::metadata(&f).ok().filter(|m| m.is_file()).map(|m| (f, m))) else { return view };
    ModelView { path: Some(file.to_string_lossy().into_owned()), version: project::version(&meta), ..view }
}

/// `held`: made things without a finished design.
fn costs(items: &[ItemView], lines: &[Line], held: &HashSet<&str>) -> HashMap<String, Cost> {
    struct Tree<'a> {
        items: HashMap<&'a str, &'a ItemView>,
        parts: HashMap<&'a str, Vec<&'a Line>>,
        held: &'a HashSet<&'a str>,
    }
    #[derive(Default)]
    struct Sum<'a> {
        known: f64,
        unpriced: HashSet<&'a str>,
        foreign: HashSet<&'a str>,
        undesigned: HashSet<&'a str>,
    }
    fn sum<'a>(key: &'a str, tree: &Tree<'a>, path: &mut Vec<&'a str>) -> Sum<'a> {
        let mut all = Sum::default();
        // What isn't in the list has no known cost, and neither has a part of itself.
        if !tree.items.contains_key(key) || path.contains(&key) {
            all.unpriced.insert(key);
            return all;
        }
        if let Some(i) = tree.items.get(key).filter(|i| !i.item.made) {
            match i.price {
                Some(p) => all.known = p / i.item.pack,
                None if i.is_foreign() => _ = all.foreign.insert(key),
                None => _ = all.unpriced.insert(key),
            }
            return all;
        }
        if tree.held.contains(key) {
            all.undesigned.insert(key);
        }
        path.push(key);
        for l in tree.parts.get(key).into_iter().flatten() {
            let each = sum(&l.child, tree, path);
            all.known += each.known * l.qty;
            all.unpriced.extend(each.unpriced);
            all.foreign.extend(each.foreign);
            all.undesigned.extend(each.undesigned);
        }
        path.pop();
        all
    }
    let mut tree = Tree { items: items.iter().map(|i| (i.item.key.as_str(), i)).collect(), parts: HashMap::new(), held };
    for l in lines {
        tree.parts.entry(&l.parent).or_default().push(l);
    }
    let cost = |s: Sum| Cost { known: s.known, unpriced: s.unpriced.len(), foreign: s.foreign.len(), undesigned: s.undesigned.len() };
    items.iter().map(|i| (i.item.key.clone(), cost(sum(&i.item.key, &tree, &mut Vec::new())))).collect()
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
            out.write_record(["Number", "Works order", "Stage", "Quantity", "Status", "Waiting for", "Started", "Finished", "File", "Steps", "Comments"]).map_err(bad)?;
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

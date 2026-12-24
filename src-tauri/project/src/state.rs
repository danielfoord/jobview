//! What the project's files come to: how far each part and works order is, what it costs, and what is wrong.

use crate::boards::{board_of, is_kicad};
use crate::rules;
use crate::sources::{self, Sourcing};
use crate::{About, Order, POUNDS, Part, Progress, Project, Purchase, Search, Source, design, digest, ids, number_of, version};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Quantities that differ by less are the same.
pub const NEAR: f64 = 1e-6;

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
    /// The list is only unfinished, or breaks a rule that it may break. It doesn't stop a change.
    pub soft: bool,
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

/// How far a part is: `State::progress`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartState {
    ToBuy,
    OnTheWay,
    Here,
    ToMake,
    BeingMade,
    Made,
}

impl std::fmt::Display for PartState {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::ToBuy => "to buy",
            Self::OnTheWay => "on the way",
            Self::Here => "here",
            Self::ToMake => "to make",
            Self::BeingMade => "being made",
            Self::Made => "made",
        })
    }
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

/// How many of each part go into one of each made part, with what is made before what is bought: what the works orders that make it take together, for each. A
/// roll that does for all of them is part of the thing. A tool isn't.
fn lines_of(p: &Project) -> Vec<Line> {
    let made: HashSet<&str> = p.parts.iter().filter(|i| i.made).map(|i| i.key.as_str()).collect();
    let shared: HashSet<&str> = p.parts.iter().filter(|i| i.shared).map(|i| i.key.as_str()).collect();
    let mut all = Vec::new();
    for parent in &p.parts {
        let makers: Vec<_> = p.orders.iter().filter(|o| o.item.as_ref() == Some(&parent.key)).collect();
        let count: f64 = makers.iter().map(|o| o.qty).sum();
        let mut line = |child: &String, qty: f64| all.push(Line { parent: parent.key.clone(), child: child.clone(), qty });
        let mut seen = HashSet::new();
        for child in makers.iter().flat_map(|o| o.parts.keys()).filter(|c| seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.parts.get(child)).sum::<f64>() / count);
        }
        for child in makers.iter().flat_map(|o| o.needs.keys()).filter(|c| shared.contains(c.as_str()) && seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.needs.get(child)).copied().fold(0.0, f64::max));
        }
    }
    // The lines of one part stay together, and in the order of the works orders.
    let place: HashMap<&str, usize> = p.parts.iter().enumerate().map(|(n, i)| (i.key.as_str(), n)).collect();
    all.sort_by_key(|l| (place[l.parent.as_str()], !made.contains(l.child.as_str())));
    all
}

/// The order of work: by stage, and in a stage by number, but for what comes before another one: what that one waits for,
/// and what makes something that it takes.
fn in_order_of_work(p: &Project) -> Vec<&Order> {
    fn visit<'a>(o: &'a Order, p: &'a Project, seen: &mut HashSet<&'a str>, all: &mut Vec<&'a Order>) {
        if !seen.insert(&o.key) {
            return;
        }
        let makes = |x: &Order| x.item.as_ref().is_some_and(|i| o.parts.contains_key(i) || o.needs.contains_key(i));
        let mut first: Vec<_> = p.orders.iter().filter(|x| x.stage == o.stage && (o.after.contains(&x.key) || makes(x))).collect();
        first.sort_by_key(|a| number_of(&a.key));
        first.into_iter().for_each(|a| visit(a, p, seen, all));
        all.push(o);
    }
    let (mut seen, mut all) = (HashSet::new(), Vec::new());
    p.orders.iter().for_each(|o| visit(o, p, &mut seen, &mut all));
    all.sort_by_key(|o| p.about.stages.iter().position(|s| *s == o.stage));
    all
}

/// `folder`: where the project is.
pub fn state(p: &Project, folder: &Path) -> State {
    let design = design(folder);
    let inside = std::fs::canonicalize(design).ok();
    let board = |file: &Path| board_of(file, inside.as_ref()?).map(|b| b.to_string_lossy().into_owned());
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
            let file = Some(design.join(&o.source)).filter(|f| is_kicad(f));
            OrderView { number: number_of(&o.key).unwrap_or_default(), order, status, waits: vec![], no_source: vec![], board: file.and_then(|f| board(&f)) }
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
        let models = own.chain(of_design).map(|m| ModelView { board: m.path.as_ref().and_then(|p| board(Path::new(p))), flat: is_kicad(Path::new(&m.name)), ..m }).collect();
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
    problems.extend(missing_files(&items, &orders, design));
    problems.extend(rules::broken(&items, &orders, &p.about.root));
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

/// What to do about a fault in the list, rather than a file that isn't there.
pub const CORRECT_IT: &str = "Correct the list, or go back to an earlier version of the file with git.";

impl Problem {
    fn new(text: String) -> Self {
        Self { text, todo: CORRECT_IT.into(), item: None, order: None, soft: false }
    }

    pub(crate) fn soft(text: String, todo: &str) -> Self {
        Self { todo: todo.into(), soft: true, ..Self::new(text) }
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
    about: &'a About,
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
                    all.push(Problem { order: Some(last.order.key.clone()), soft: true, ..Problem::new(format!("{} can never start: it needs {text}.", last.title())) });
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
fn missing_files(items: &[ItemView], orders: &[OrderView], design: &Path) -> Vec<Problem> {
    let todo = format!("Files of the design are looked for in {}. Bring them there, or take them off their parts and works orders.", design.display());
    let new = |name: &str, of: &str| Problem { todo: todo.clone(), ..Problem::new(format!("The file {name} of {of} isn't there.")) };
    let mut gone: Vec<(&str, Problem)> = Vec::new();
    for i in items {
        gone.extend(i.models.iter().filter(|m| m.path.is_none()).map(|m| (m.name.as_str(), Problem { item: Some(i.item.key.clone()), ..new(&m.name, &i.item.name) })));
    }
    // A print file is named with the part that it makes.
    let known: HashSet<&str> = items.iter().flat_map(|i| &i.models).map(|m| m.name.as_str()).collect();
    for o in orders {
        let file = o.order.source.as_str();
        if !file.is_empty() && !known.contains(file) && !design.join(file).exists() {
            gone.push((file, Problem { order: Some(o.order.key.clone()), ..new(file, &o.title()) }));
        }
    }
    if let [(first, _), .., (last, _)] = gone[..]
        && gone.len() > 5
    {
        return vec![Problem { todo, ..Problem::new(format!("{} files of the design aren't there, from {first} to {last}.", gone.len())) }];
    }
    gone.into_iter().map(|(_, p)| p).collect()
}

/// Fills in where a model's file is, if it is there.
fn seen(view: ModelView, file: Option<PathBuf>) -> ModelView {
    let Some((file, meta)) = file.and_then(|f| std::fs::metadata(&f).ok().filter(|m| m.is_file()).map(|m| (f, m))) else { return view };
    ModelView { path: Some(file.to_string_lossy().into_owned()), version: version(&meta), ..view }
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

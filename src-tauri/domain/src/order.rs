//! A works order: a job, with its steps and what it takes.

use crate::Project;
use crate::design::{Disk, is_kicad, is_print};
use crate::part::PartView;
use crate::stock::Stock;
use crate::values::{NEAR, Quantities, above_zero, one, quantities, some_date};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// `orders/WO-001.toml`. The name of the file is its number, and what others call it by.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    /// `WO-001`. Not in the file.
    #[serde(default, skip_deserializing)]
    pub key: String,
    pub name: String,
    pub stage: String,
    /// None if nobody said, or if none of them fits.
    #[serde(default)]
    pub kind: Option<Kind>,
    /// The part it makes. A check or a decision makes nothing.
    #[serde(default)]
    pub makes: Option<String>,
    #[serde(default = "one", deserialize_with = "above_zero")]
    pub quantity: f64,
    /// The design's file that it is about.
    #[serde(default)]
    pub file: String,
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

/// What sort of work an order is: docs/domain-model.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Decide,
    Design,
    Print,
    /// The components onto a circuit board.
    Solder,
    Assemble,
    Check,
}

/// As in the file.
impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::Decide => "decide",
            Self::Design => "design",
            Self::Print => "print",
            Self::Solder => "solder",
            Self::Assemble => "assemble",
            Self::Check => "check",
        })
    }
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

pub fn number_of(order: &str) -> Option<i64> {
    let digits = order.strip_prefix("WO-")?;
    (digits.len() <= 9 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?.filter(|n| *n > 0)
}

pub fn order_key(number: i64) -> String {
    format!("WO-{number:03}")
}

const NO_ORDER: &str = "that isn't a works order, such as \"WO-012\"";

pub(crate) fn maybe_order<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let text = String::deserialize(from)?;
    number_of(&text).map(|n| Some(order_key(n))).ok_or_else(|| D::Error::custom(NO_ORDER))
}
pub(crate) fn orders<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    let all = Vec::<String>::deserialize(from)?;
    all.iter().map(|t| number_of(t).map(order_key).ok_or_else(|| D::Error::custom(format!("`{t}`: {NO_ORDER}")))).collect()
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
    /// The same if that is a print file.
    pub print: Option<String>,
}

impl OrderView {
    /// What it takes isn't settled: nobody has designed it, or the design isn't approved.
    pub(crate) fn is_undesigned(&self) -> bool {
        !self.order.hold.is_empty() || self.waits.iter().any(|w| matches!(w, Wait::Design { .. }))
    }

    /// `WO-012 Frame`
    pub fn title(&self) -> String {
        format!("WO-{:03} {}", self.number, self.order.name)
    }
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
        part: String,
        short: f64,
        coming: f64,
    },
    Hold {
        text: String,
    },
    /// The design of the part that it makes, until the user has approved it.
    Design {
        part: String,
    },
    /// The trial piece of the part that it makes, which another order makes first.
    Trial {
        part: String,
    },
    /// A part or an order that isn't in the list.
    Missing {
        key: String,
    },
}

impl OrderView {
    /// Whether it can start is worked out later, by `settle`.
    pub(crate) fn of(o: &Order, disk: &Disk) -> Self {
        let mut order = o.clone();
        let status = match order.status.take() {
            Some(Progress::Done) => Status::Done,
            Some(Progress::Started) => Status::Started,
            None => Status::Waiting,
        };
        let there = |is: fn(&Path) -> bool| disk.order_files.get(&o.file).cloned().flatten().filter(|_| is(Path::new(&o.file)));
        Self { number: number_of(&o.key).unwrap_or_default(), order, status, waits: vec![], no_source: vec![], board: there(is_kicad), print: there(is_print) }
    }

    /// It has begun, so what it takes is taken.
    pub fn has_begun(&self) -> bool {
        matches!(self.status, Status::Started | Status::Done)
    }
}

/// Which of the orders that make a part makes its trial piece: the first that wasn't done before the files were approved.
/// `makers`: in the order of work.
pub(crate) fn of_trial<'a>(mut makers: impl Iterator<Item = &'a OrderView>, approved_on: &str) -> Option<&'a OrderView> {
    makers.find(|o| o.status != Status::Done || o.order.done_on.as_deref().is_none_or(|on| on >= approved_on))
}

/// The order of work: by stage, and in a stage by number, but for what comes before another one: what that one waits for,
/// and what makes something that it takes.
pub(crate) fn in_order_of_work(p: &Project) -> Vec<&Order> {
    fn visit<'a>(o: &'a Order, p: &'a Project, seen: &mut HashSet<&'a str>, all: &mut Vec<&'a Order>) {
        if !seen.insert(&o.key) {
            return;
        }
        let makes = |x: &Order| x.makes.as_ref().is_some_and(|i| o.parts.contains_key(i) || o.needs.contains_key(i));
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

/// Says of each that hasn't begun what it waits for, and which can start. `open`: the parts with a design that isn't
/// approved. `untried`: the orders that wait for a trial piece.
pub(crate) fn settle(orders: &mut [OrderView], parts: &[PartView], stock: &Stock, open: &HashSet<&str>, untried: &HashSet<String>) {
    let by_key: HashMap<&str, &PartView> = parts.iter().map(|i| (i.part.key.as_str(), i)).collect();
    let known: HashSet<String> = orders.iter().map(|o| o.order.key.clone()).collect();
    for o in orders.iter_mut().filter(|o| o.status == Status::Waiting) {
        let hold = (!o.order.hold.is_empty()).then(|| Wait::Hold { text: o.order.hold.clone() });
        let design = o.order.makes.as_ref().filter(|k| open.contains(k.as_str())).map(|k| Wait::Design { part: k.clone() });
        let trial = o.order.makes.as_ref().filter(|_| untried.contains(&o.order.key)).map(|k| Wait::Trial { part: k.clone() });
        let after = o.order.after.iter().filter(|a| !stock.is_done(a));
        let after = after.map(|a| if known.contains(a) { Wait::Order { order: a.clone() } } else { Wait::Missing { key: a.clone() } });
        let gone = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| !by_key.contains_key(k.as_str())).map(|k| Wait::Missing { key: k.clone() });
        let short = |k: &String, q: f64, have: f64| {
            let arrived = if by_key[k.as_str()].part.made { 0.0 } else { stock.arrived(k) };
            (have < q - NEAR).then(|| Wait::Part { part: k.clone(), short: q - have, coming: stock.bought(k) - arrived })
        };
        // What isn't used up only has to have arrived once.
        let parts = o.order.parts.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.free));
        let needs = o.order.needs.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.arrived));
        o.no_source = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| by_key.get(k.as_str()).is_some_and(|i| i.no_source)).cloned().collect();
        o.waits = hold.into_iter().chain(design).chain(trial).chain(after).chain(parts).chain(needs).chain(gone).collect();
        if o.waits.is_empty() {
            o.status = Status::Ready;
        }
    }
}

//! Every change to a project, and whether it is allowed.
//!
//! The page and the MCP server send the same ones. Changes to the list itself say in plain words what they did, for a
//! preview.

mod buying;
mod comments;
mod designing;
mod meant;
mod models;
mod orders;
mod parts;
mod revisions;
mod trials;
mod work;

pub use buying::{Bought, Quote};
pub use comments::Comments;
pub use designing::DesignEdit;
pub use meant::{find_order, find_part};
pub use models::ModelRef;
pub use orders::{Need, NewOrder, OrderChange};
pub use parts::{NewPart, PartChange, Use};
pub use trials::Measured;

use crate::check::{Found, Printer, Test};
use crate::rules::CORRECT_IT;
use crate::values::NEAR;
use crate::{Project, State};
use meant::any_part;
pub(crate) use meant::filled;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

/// Why not, in words for the user.
pub type Res<T> = Result<T, String>;

/// What a change has to ask of whoever keeps the project.
pub trait World {
    /// Such as `2026-05-01`.
    fn today(&self) -> String;

    /// Other when the file has changed. An error if it can't be read.
    fn version_of(&self, file: &Path) -> Res<String>;

    /// The path in the design of a file that is there, whether given whole or from the design's folder. None if it is
    /// somewhere else, or among the project's own copies.
    fn in_design(&self, file: &Path) -> Option<String>;

    /// Another once the contents of this file of the design change. An error if it can't be read.
    fn digest_of(&self, file: &str) -> Res<String>;

    /// Runs those of the tests that this computer can, on these files of the design. The others are left out.
    fn run(&self, tests: &[Test], files: &[String], printer: Option<&Printer>) -> Vec<(Test, Found)>;

    /// What the things in a STEP file of the design are called. Nothing for any other file.
    fn names_in(&self, file: &str) -> Vec<String>;

    /// What a project comes to, with its files as they are now.
    fn state(&self, project: &Project) -> State;
}

#[derive(Debug, Clone, Deserialize)]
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
        part: String,
        price: Option<f64>,
        shop: String,
        url: String,
    },
    /// Changes one of a part's sources, or adds one if there is no id.
    Source {
        part: String,
        id: Option<i64>,
        quote: Quote,
        /// Puts it before the others.
        #[serde(default)]
        first: bool,
    },
    RemoveSource {
        part: String,
        id: i64,
    },
    /// Buys it from this one: puts it before its other sources.
    PreferSource {
        part: String,
        id: i64,
    },
    /// The user looked for it and found nothing. No note takes that back.
    Searched {
        part: String,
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
    /// Links a file of the design, or copies any other into the project.
    AddModel {
        part: String,
        path: String,
    },
    RemoveModel {
        id: i64,
    },
    /// Changes the list itself. All of them, or none if one is refused.
    Edit {
        edits: Vec<Edit>,
    },
    /// Begins the design of a part that is made.
    StartDesign {
        part: String,
    },
    /// Changes what a design is based on. All of them, or none if one is refused.
    Design {
        part: String,
        changes: Vec<DesignEdit>,
    },
    /// What the user says of a revision. Only the window sends it: the MCP server has no tool that does.
    Review {
        part: String,
        /// The one that was looked at.
        revision: u32,
        approved: bool,
        #[serde(default)]
        comment: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    AddPart(NewPart),
    ChangePart(PartChange),
    /// It is replaced by another, or not needed. Its purchases stay.
    RetirePart {
        part: String,
        replaced_by: Option<String>,
        /// How many of the new one take the place of one of the old. 1 if left out.
        each: Option<f64>,
    },
    /// Undoes only the retiring. What used the part doesn't use it again by itself.
    BringBackPart {
        part: String,
    },
    /// Only the parts that change. None of a part takes it out.
    SetOrderParts {
        order: String,
        parts: Vec<Need>,
    },
    AddOrder(NewOrder),
    ChangeOrder(OrderChange),
    RemoveOrder {
        order: String,
    },
    SetComments(Comments),
    /// What prints are made on. A test whether they fit needs it.
    SetPrinter {
        name: String,
        /// Width, depth and height, in mm.
        size: [f64; 3],
    },
    /// Links a file of the design, or copies any other into the project.
    AddModel {
        part: String,
        path: String,
        /// Which parts of the design's file it is: those whose name starts with one of these.
        names: Option<Vec<String>>,
    },
    ReplaceModel {
        part: String,
        model: Option<ModelRef>,
        path: String,
        names: Option<Vec<String>>,
    },
    RemoveModel {
        part: String,
        model: Option<ModelRef>,
    },
}

/// Tells null, which takes a value away, from nothing said.
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(from: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(from).map(Some)
}

/// A project after a change. Nothing is kept yet.
pub struct Changed {
    pub project: Project,
    pub state: State,
    /// Each part of the change in plain words.
    pub says: Vec<String>,
    /// What it brings that is worth a second look.
    pub doubts: Vec<String>,
}

impl Project {
    /// All of a change, or why not.
    pub fn changed(&self, change: Change, world: &impl World) -> Res<Changed> {
        let before = world.state(self);
        let mut project = self.clone();
        let edited = matches!(change, Change::Edit { .. });
        let says = make(&mut project, &before, change, world)?;
        let state = world.state(&project);
        // Nothing may be used that isn't there, whichever way the change went about it.
        let free: HashMap<_, _> = before.parts.iter().map(|i| (&i.part.key, i.free)).collect();
        if let Some(i) = state.parts.iter().find(|i| i.free < -NEAR && i.free < free.get(&i.part.key).copied().unwrap_or(0.0) - NEAR) {
            return Err(format!("Can't undo that: {} is already used in another order.", i.part.name));
        }
        let doubts = if edited { judge(&before, &state)? } else { vec![] };
        Ok(Changed { project, state, says, doubts })
    }
}

/// Says what it did, if it is about the list or a design.
fn make(p: &mut Project, now: &State, change: Change, world: &impl World) -> Res<Vec<String>> {
    match change {
        Change::Edit { edits } => edit_all(p, now, edits, world),
        Change::StartDesign { part } => designing::start(p, now, &part).map(|says| vec![says]),
        Change::Design { part, changes } => designing::change_all(p, now, &part, changes, world),
        Change::Review { part, revision, approved, comment } => revisions::review(p, now, &part, revision, approved, &comment, &world.today()).map(|says| vec![says]),
        change => record(p, now, change, world).map(|()| vec![]),
    }
}

/// What the user did: work, purchases, and where to buy.
fn record(p: &mut Project, now: &State, change: Change, world: &impl World) -> Res<()> {
    let today = world.today();
    let listed = |key: &str| now.parts.iter().find(|i| i.part.key == key).ok_or("There is no such part.");
    match change {
        Change::Start { order } => work::start(p, now, &order, &today),
        Change::Finish { order } => work::finish(p, now, &order, &today),
        Change::Reopen { order } => work::reopen(p, now, &order),
        Change::Step { order, step, done } => work::tick(p, now, &order, &step, done),
        Change::Price { part, price, shop, url } => buying::set_price(buying::bought_part(p, now, &part)?, price, shop, url, &today),
        Change::Source { part, id, quote, first } => buying::save_source(buying::bought_part(p, now, &part)?, id, quote, first, &today),
        Change::RemoveSource { part, id } => buying::drop_source(buying::bought_part(p, now, &part)?, id),
        Change::PreferSource { part, id } => buying::prefer(buying::bought_part(p, now, &part)?, id),
        Change::Searched { part, note } => buying::searched(buying::bought_part(p, now, &part)?, note, &today),
        Change::Buy { lines, date, arrived } => buying::buy(p, now, lines, date, arrived),
        Change::Arrive { ids, date } => buying::arrive(p, ids, date),
        Change::Unbuy { id } => buying::unbuy(p, id),
        Change::AddModel { part, path } => models::add_model(p, listed(&part)?, &path, None, world).map(drop),
        Change::RemoveModel { id } => {
            let of = now.parts.iter().find(|i| i.models.iter().any(|m| m.id == Some(id))).ok_or("There is no such model file.")?;
            models::drop_model(p, of, Some(ModelRef::Id(id))).map(drop)
        }
        Change::Edit { .. } | Change::StartDesign { .. } | Change::Design { .. } | Change::Review { .. } => make(p, now, change, world).map(drop),
    }
}

/// Changes the list itself. Says what it did.
fn edit(p: &mut Project, now: &State, edit: Edit, world: &impl World) -> Res<String> {
    match edit {
        Edit::AddPart(new) => parts::add_part(p, now, new, &world.today()),
        Edit::ChangePart(change) => parts::change_part(p, now, change),
        Edit::RetirePart { part, replaced_by, each } => parts::retire(p, now, &part, replaced_by, each),
        Edit::BringBackPart { part } => parts::bring_back(p, now, &part),
        Edit::SetOrderParts { order, parts } => orders::change_parts(p, now, &order, &parts),
        Edit::AddOrder(new) => orders::add_order(p, now, new),
        Edit::ChangeOrder(change) => orders::change_order(p, now, change),
        Edit::RemoveOrder { order } => orders::take_off(p, now, &order),
        Edit::SetComments(c) => comments::comment(p, now, c),
        Edit::SetPrinter { name, size } => {
            if size.iter().any(|s| !s.is_finite() || *s <= 0.0) {
                return Err("A printer's width, depth and height are more than 0.".into());
            }
            let printer = Printer { name: filled(&name, "The printer's name")?, size };
            let says = format!("Prints are made on: {printer}");
            p.about.printer = Some(printer);
            Ok(says)
        }
        Edit::AddModel { part, path, names } => {
            let i = any_part(now, &part)?;
            Ok(format!("{}: {}", i.part.name, models::add_model(p, i, &path, names, world)?))
        }
        Edit::ReplaceModel { part, model, path, names } => {
            let i = any_part(now, &part)?;
            Ok(format!("{}: {}", i.part.name, models::replace_model(p, i, model, &path, names, world)?))
        }
        Edit::RemoveModel { part, model } => {
            let i = any_part(now, &part)?;
            let (old, link) = models::drop_model(p, i, model)?;
            Ok(if link.is_some() { format!("{}: no longer linked to {old}", i.part.name) } else { format!("{}: model file {old} removed", i.part.name) })
        }
    }
}

/// One after the other, each on what the one before it left. Says what each did.
fn edit_all(p: &mut Project, now: &State, edits: Vec<Edit>, world: &impl World) -> Res<Vec<String>> {
    let of = edits.len();
    if of == 0 {
        return Err("What is to change?".into());
    }
    let mut says = Vec::new();
    let mut later: Option<State> = None;
    for (n, one) in edits.into_iter().enumerate() {
        says.push(edit(p, later.as_ref().unwrap_or(now), one, world).map_err(|e| if of == 1 { e } else { format!("Change {} of {of}: {e}", n + 1) })?);
        later = Some(world.state(p));
    }
    Ok(says)
}

/// Refuses a list in which works orders wait for each other or something is missing, if it wasn't so before.
/// Otherwise gives what the changes bring that is worth a second look.
fn judge(before: &State, after: &State) -> Res<Vec<String>> {
    // Missing model files are looked for on the disk, so they are no fault of the change.
    let faults = |s: &State| s.problems.iter().filter(|p| p.todo == CORRECT_IT && !p.soft).map(|p| p.text.clone()).collect::<Vec<_>>();
    let (was, is) = (faults(before), faults(after));
    // By number: one that was there reads differently once a name in it has changed.
    if is.len() > was.len() {
        return Err(is.into_iter().filter(|p| !was.contains(p)).collect::<Vec<_>>().join(" "));
    }
    let was = doubts(before);
    Ok(doubts(after).into_iter().filter(|d| !was.contains(d)).collect())
}

fn doubts(s: &State) -> Vec<String> {
    let mut all: Vec<_> = s.problems.iter().filter(|p| p.soft).map(|p| p.text.clone()).collect();
    for i in s.parts.iter().filter(|i| !i.part.retired && i.part.key != s.root) {
        let name = &i.part.name;
        let made: f64 = s.orders.iter().filter(|o| o.order.makes.as_ref() == Some(&i.part.key)).map(|o| o.order.quantity).sum();
        if i.part.made && !i.part.trial && i.needed > 0.0 && made > i.needed + NEAR {
            all.push(format!("The works orders make {made} of {name}, but {} are needed.", i.needed));
        }
    }
    all
}

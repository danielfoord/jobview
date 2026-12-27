//! The rules of docs/domain-model.md, and what breaks them.
//!
//! - `faults`: the rules that say **must**. A change that breaks one is refused.
//! - `gaps`: the others. What breaks one is pointed out.
//! - `files`: files that aren't there.

mod faults;
mod files;
mod gaps;

use crate::Project;
use crate::bill::Line;
use crate::design::Disk;
use crate::designing::{DesignView, Phase};
use crate::order::{OrderView, Status};
use crate::part::PartView;
use crate::project::About;
use crate::purchase::Purchase;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub text: String,
    /// What to do about it.
    pub todo: String,
    /// The part or works order to look at, if it is there.
    pub part: Option<String>,
    pub order: Option<String>,
    /// The list is only unfinished, or breaks a rule that it may break. It doesn't stop a change.
    pub soft: bool,
}

/// What to do about a fault in the list, rather than a file that isn't there.
pub const CORRECT_IT: &str = "Correct the list, or go back to an earlier version of the file with git.";

impl Problem {
    fn new(text: String) -> Self {
        Self { text, todo: CORRECT_IT.into(), part: None, order: None, soft: false }
    }

    pub(crate) fn soft(text: String, todo: &str) -> Self {
        Self { todo: todo.into(), soft: true, ..Self::new(text) }
    }
}

/// All that a rule looks at.
struct List<'a> {
    by_key: HashMap<&'a str, &'a PartView>,
    parts: &'a [PartView],
    orders: &'a [OrderView],
    lines: &'a [Line],
    purchases: &'a [Purchase],
    about: &'a About,
    disk: &'a Disk,
    /// The parts with a design that isn't released. Their files aren't settled yet.
    unreleased: HashSet<&'a str>,
    /// The parts with a design. The first order that makes one is tried before the others start.
    designed: HashSet<&'a str>,
}

impl List<'_> {
    fn part(&self, key: &str) -> String {
        self.by_key.get(key).map_or(format!("`{key}`"), |i| i.part.name.clone())
    }
}

/// The worst first.
pub(crate) fn problems(p: &Project, disk: &Disk, parts: &[PartView], orders: &[OrderView], designs: &[DesignView], lines: &[Line], circles: &[Vec<String>]) -> Vec<Problem> {
    let by_key = parts.iter().map(|i| (i.part.key.as_str(), i)).collect();
    let unreleased = designs.iter().filter(|d| d.phase != Phase::Released).map(|d| d.design.part.as_str()).collect();
    let designed = designs.iter().map(|d| d.design.part.as_str()).collect();
    let list = List { by_key, parts, orders, lines, purchases: &p.purchases, about: &p.about, disk, unreleased, designed };
    let mut all = list.missing();
    let strays = p.models.keys().filter(|k| !list.by_key.contains_key(k.as_str()));
    all.extend(strays.map(|k| Problem::new(format!("The folder models/{k} is for a part that isn't in the parts list."))));
    for d in &p.designs {
        match list.by_key.get(d.part.as_str()) {
            None => all.push(Problem::new(format!("The file designs/{}.toml is for a part that isn't in the parts list.", d.part))),
            Some(i) if !i.part.made => all.push(Problem { part: Some(d.part.clone()), ..Problem::new(format!("{} has a design, but is bought.", i.part.name)) }),
            Some(_) => {}
        }
    }
    all.extend(circles.iter().map(|circle| list.part_of_itself(circle)));
    all.extend(list.stuck());
    all.extend(files::missing_files(&list));
    all.extend(gaps::gaps(&list));
    for d in designs.iter().filter(|d| !d.phase.is_approved()) {
        for o in orders.iter().filter(|o| o.status == Status::Started && o.order.makes.as_ref() == Some(&d.design.part)) {
            let text = format!("{} has been started, but the design of {} isn't approved.", o.title(), list.part(&d.design.part));
            all.push(Problem { order: Some(o.order.key.clone()), ..Problem::soft(text, "Look at the design and approve it, or put the order back to not started.") });
        }
    }
    all
}

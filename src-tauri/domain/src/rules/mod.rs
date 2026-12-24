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
use crate::order::OrderView;
use crate::part::ItemView;
use crate::project::About;
use crate::purchase::Purchase;
use serde::Serialize;
use std::collections::HashMap;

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

/// All that a rule looks at.
struct List<'a> {
    by_key: HashMap<&'a str, &'a ItemView>,
    items: &'a [ItemView],
    orders: &'a [OrderView],
    lines: &'a [Line],
    purchases: &'a [Purchase],
    about: &'a About,
    disk: &'a Disk,
}

impl List<'_> {
    fn item(&self, key: &str) -> String {
        self.by_key.get(key).map_or(format!("`{key}`"), |i| i.item.name.clone())
    }
}

/// The worst first.
pub(crate) fn problems(p: &Project, disk: &Disk, items: &[ItemView], orders: &[OrderView], lines: &[Line], circles: &[Vec<String>]) -> Vec<Problem> {
    let by_key = items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    let list = List { by_key, items, orders, lines, purchases: &p.purchases, about: &p.about, disk };
    let mut all = list.missing();
    let strays = p.models.keys().filter(|k| !list.by_key.contains_key(k.as_str()));
    all.extend(strays.map(|k| Problem::new(format!("The folder models/{k} is for a part that isn't in the parts list."))));
    all.extend(circles.iter().map(|circle| list.part_of_itself(circle)));
    all.extend(list.stuck());
    all.extend(files::missing_files(&list));
    all.extend(gaps::gaps(&list));
    all
}

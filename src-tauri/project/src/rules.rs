//! The rules of docs/domain-model.md that a list may break while it is unfinished. What breaks one is named, not refused.

use crate::state::{ItemView, NEAR, OrderView, Problem};
use crate::{Kind, step};
use std::collections::{HashMap, HashSet};
use std::path::Path;

struct List<'a> {
    items: &'a [ItemView],
    by_key: HashMap<&'a str, &'a ItemView>,
    orders: &'a [OrderView],
}

/// `root`: the part that is the whole build.
pub fn broken(items: &[ItemView], orders: &[OrderView], root: &str) -> Vec<Problem> {
    let list = List { items, by_key: items.iter().map(|i| (i.item.key.as_str(), i)).collect(), orders };
    let of_orders = orders.iter().flat_map(|o| match o.order.kind {
        Some(Kind::Print) => list.print(o),
        Some(Kind::Solder) => list.solder(o),
        Some(Kind::Assemble) => made_by(o, "puts something together").into_iter().collect(),
        Some(Kind::Decide | Kind::Design | Kind::Check) => list.makes_nothing(o),
        None => vec![],
    });
    let mut all = list.made_and_taken(root);
    all.extend(of_orders);
    all.extend(list.same_file());
    all.extend(list.names());
    all
}

fn of_item(i: &ItemView, text: String, todo: &str) -> Problem {
    Problem { item: Some(i.item.key.clone()), ..Problem::soft(text, todo) }
}

fn of_order(o: &OrderView, text: String, todo: &str) -> Problem {
    Problem { order: Some(o.order.key.clone()), ..Problem::soft(text, todo) }
}

fn made_by(o: &OrderView, what: &str) -> Option<Problem> {
    let text = || format!("{} {what}, but doesn't say what it makes.", o.title());
    o.order.item.is_none().then(|| of_order(o, text(), "Add an order that makes the part, and remove this one. Or give this one another kind."))
}

const MATERIAL: &str = "If it is filament, set its material, such as PLA. If not, let an “assemble” order take it.";
const ANOTHER_KIND: &str = "Take that out of the order, or give the order another kind.";
const DESIGN_FILES: &str = "Add it to the part's `design_files` in parts.toml.";

impl List<'_> {
    fn name(&self, key: &str) -> String {
        self.by_key.get(key).map_or(format!("`{key}`"), |i| i.item.name.clone())
    }

    /// What it uses up, but for what isn't in the list: that is named already.
    fn uses(&self, o: &OrderView) -> Vec<&ItemView> {
        o.order.parts.keys().filter_map(|k| self.by_key.get(k.as_str()).copied()).collect()
    }

    fn makes(&self, o: &OrderView) -> Option<&ItemView> {
        self.by_key.get(o.order.item.as_deref()?).copied()
    }

    /// Rules 3 and 4.
    fn made_and_taken(&self, root: &str) -> Vec<Problem> {
        let mut all = Vec::new();
        for i in self.items.iter().filter(|i| !i.item.retired) {
            let (key, name) = (&i.item.key, &i.item.name);
            let maker = self.orders.iter().find(|o| o.order.item.as_ref() == Some(key));
            match maker {
                // A new project has only the part that it is all for.
                None if i.item.made && !self.orders.is_empty() => {
                    all.push(of_item(i, format!("No works order makes {name}."), "Add the works order that makes it, or retire the part."))
                }
                Some(o) if !i.item.made => {
                    all.push(of_item(i, format!("{name} is a part to buy, but {} makes it.", o.title()), "In parts.toml, set `made = true` for it. Or remove that order."))
                }
                _ => (),
            }
            let taken = i.needed > NEAR || self.orders.iter().any(|o| o.order.parts.contains_key(key) || o.order.needs.contains_key(key));
            if !taken && !i.item.trial && key != root {
                let so = if i.item.made { "" } else { ", so it isn't on the buying list" };
                all.push(of_item(i, format!("No works order takes {name}{so}."), "Add it to the parts of the works order that takes it, or retire it."));
            }
        }
        all
    }

    /// Rules 6 to 8, but for two orders with one file.
    fn print(&self, o: &OrderView) -> Vec<Problem> {
        let mut all: Vec<_> = made_by(o, "is a print").into_iter().collect();
        let uses = self.uses(o);
        for i in uses.iter().filter(|i| i.item.material.is_empty()) {
            all.push(of_order(o, format!("{} is a print, but takes {}, which isn't marked as filament.", o.title(), i.item.name), MATERIAL));
        }
        let mut materials: Vec<&str> = Vec::new();
        for i in uses.iter().filter(|i| !i.item.material.is_empty()) {
            if !materials.iter().any(|m| m.eq_ignore_ascii_case(&i.item.material)) {
                materials.push(&i.item.material);
            }
        }
        if materials.len() > 1 {
            let text = format!("{} prints with more than one material: {}.", o.title(), materials.join(", "));
            all.push(of_order(o, text, "Make an order for each material, or change the filament."));
        }
        // Until it is designed there are no files.
        if !o.order.hold.is_empty() {
            return all;
        }
        let file = o.order.source.as_str();
        if file.is_empty() {
            all.push(of_order(o, format!("{} is a print, but has no print file.", o.title()), "Write the path of its print file in the order's File."));
        }
        if let Some(i) = self.makes(o) {
            if !file.is_empty() && !i.models.iter().any(|m| m.name == file) {
                all.push(of_item(i, format!("{} is printed from {file}, which isn't one of its design files.", i.item.name), DESIGN_FILES));
            }
            if !i.models.iter().any(|m| step::is_step(Path::new(&m.name)) && !m.parts.is_empty()) {
                let text = format!("{} has no STEP file that names what is printed, so nothing leads from the design to it.", i.item.name);
                all.push(of_item(i, text, "Add the STEP file to the part's `design_files` in parts.toml, with the names in it under `parts`."));
            }
        }
        all
    }

    /// The other half of rule 6. One order may come after the other: the first is tried before the second is made.
    fn same_file(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        let prints: Vec<_> = self.orders.iter().filter(|o| o.order.kind == Some(Kind::Print) && !o.order.source.is_empty()).collect();
        for (n, o) in prints.iter().enumerate() {
            let Some(first) = prints[..n].iter().find(|x| x.order.source == o.order.source) else { continue };
            if first.order.item != o.order.item {
                let text = format!("{} and {} print the same file, but make different parts.", first.title(), o.title());
                all.push(of_order(o, text, "One print file makes one part. Correct the file or the part of one of them."));
            } else if !self.comes_after(o, &first.order.key) && !self.comes_after(first, &o.order.key) {
                let todo = "Make it one order with a quantity. If the first is to be tried before the second, let the second wait for it.";
                all.push(of_order(o, format!("{} and {} print the same file.", first.title(), o.title()), todo));
            }
        }
        all
    }

    fn comes_after(&self, o: &OrderView, key: &str) -> bool {
        let (mut seen, mut left) = (HashSet::new(), vec![&o.order]);
        while let Some(o) = left.pop() {
            if o.after.iter().any(|a| a == key) {
                return true;
            }
            left.extend(self.orders.iter().map(|x| &x.order).filter(|x| o.after.contains(&x.key) && seen.insert(x.key.as_str())));
        }
        false
    }

    /// Rules 9 and 10.
    fn solder(&self, o: &OrderView) -> Vec<Problem> {
        let mut all: Vec<_> = made_by(o, "is a board to solder").into_iter().collect();
        if !o.order.hold.is_empty() {
            return all;
        }
        let uses = self.uses(o);
        for i in uses.iter().filter(|i| i.item.made) {
            let todo = "Let an “assemble” order put the two together.";
            all.push(of_order(o, format!("{} solders components, but takes {}, which is made.", o.title(), i.item.name), todo));
        }
        let boards: Vec<_> = uses.iter().filter(|i| i.item.bare_board).map(|i| i.item.name.as_str()).collect();
        match boards[..] {
            [_] => (),
            [] => {
                all.push(of_order(o, format!("{} solders components, but takes no bare board.", o.title()), "Add the bare board to its parts, and mark that part as a bare board."))
            }
            _ => all.push(of_order(o, format!("{} takes more than one bare board: {}.", o.title(), boards.join(", ")), "Make an order for each board.")),
        }
        // One that isn't there is named for itself.
        if let Some(i) = self.makes(o).filter(|i| i.models.iter().all(|m| m.path.is_some() && m.board.is_none())) {
            let todo = "Add the `.kicad_pcb`, or a STEP file with the same name beside it, to the part's `design_files` in parts.toml.";
            all.push(of_item(i, format!("{} has no KiCad board among its design files.", i.item.name), todo));
        }
        all
    }

    /// Rule 11.
    fn makes_nothing(&self, o: &OrderView) -> Vec<Problem> {
        let kind = o.order.kind.map(|k| k.to_string()).unwrap_or_default();
        let mut all = Vec::new();
        if let Some(i) = &o.order.item {
            all.push(of_order(o, format!("{} is of the kind {kind}, which makes nothing, but it makes {}.", o.title(), self.name(i)), "Give the order another kind."));
        }
        if !o.order.parts.is_empty() {
            let what: Vec<_> = o.order.parts.keys().map(|k| self.name(k)).collect();
            all.push(of_order(o, format!("{} is of the kind {kind}, which uses nothing up, but it takes {}.", o.title(), what.join(", ")), ANOTHER_KIND));
        }
        all
    }

    /// Names that aren't in the STEP file where they are looked for.
    fn names(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        for i in self.items.iter().filter(|i| !i.item.retired) {
            for m in i.models.iter().filter(|m| !m.parts.is_empty()) {
                let Some(names) = m.path.as_ref().and_then(|p| step::names(Path::new(p), &m.version)) else { continue };
                for part in m.parts.iter().filter(|p| !names.iter().any(|n| n.starts_with(p.as_str()))) {
                    let todo = "Correct the name under the part's `design_files` in parts.toml, or in the design.";
                    all.push(of_item(i, format!("{} is “{part}” in {}, but nothing there is called that.", i.item.name, m.name), todo));
                }
            }
        }
        all
    }
}

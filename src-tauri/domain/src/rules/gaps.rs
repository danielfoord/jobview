//! What a list may lack while it is unfinished. It is pointed out, and never stops a change.

use super::{List, Problem};
use crate::design::is_step;
use crate::order::{Kind, OrderView, Status};
use crate::part::PartView;
use crate::values::NEAR;
use std::collections::HashSet;
use std::path::Path;

pub(super) fn gaps(list: &List) -> Vec<Problem> {
    let of_orders = list.orders.iter().flat_map(|o| match o.order.kind {
        Some(Kind::Print) => list.print(o),
        Some(Kind::Solder) => list.solder(o),
        Some(Kind::Assemble) => made_by(o, "puts something together").into_iter().collect(),
        Some(Kind::Decide | Kind::Design | Kind::Check) => list.makes_nothing(o),
        None => vec![],
    });
    let mut all = list.made_and_taken();
    all.extend(of_orders);
    all.extend(list.same_file());
    all.extend(list.names());
    all.extend(list.copies());
    all
}

fn of_item(i: &PartView, text: String, todo: &str) -> Problem {
    Problem { part: Some(i.part.key.clone()), ..Problem::soft(text, todo) }
}

fn of_order(o: &OrderView, text: String, todo: &str) -> Problem {
    Problem { order: Some(o.order.key.clone()), ..Problem::soft(text, todo) }
}

fn made_by(o: &OrderView, what: &str) -> Option<Problem> {
    let text = || format!("{} {what}, but doesn't say what it makes.", o.title());
    o.order.makes.is_none().then(|| of_order(o, text(), "Add an order that makes the part, and remove this one. Or give this one another kind."))
}

const MATERIAL: &str = "If it is filament, set its material, such as PLA. If not, let an “assemble” order take it.";
const ANOTHER_KIND: &str = "Take that out of the order, or give the order another kind.";
const DESIGN_FILES: &str = "Add it to the part's `design_files` in parts.toml.";

fn a_few(all: &[String], between: &str) -> String {
    const MOST: usize = 5;
    let more = all.len().saturating_sub(MOST);
    let first = all[..all.len() - more].join(between);
    if more == 0 { first } else { format!("{first} and {more} more") }
}

impl List<'_> {
    /// What it uses up, but for what isn't in the list: that is named already.
    fn uses(&self, o: &OrderView) -> Vec<&PartView> {
        o.order.parts.keys().filter_map(|k| self.by_key.get(k.as_str()).copied()).collect()
    }

    fn makes(&self, o: &OrderView) -> Option<&PartView> {
        self.by_key.get(o.order.makes.as_deref()?).copied()
    }

    /// It isn't designed, or the files of its design aren't released.
    fn has_no_files_yet(&self, o: &OrderView) -> bool {
        !o.order.hold.is_empty() || o.order.makes.as_deref().is_some_and(|k| self.unreleased.contains(k))
    }

    /// Rules 3 and 4.
    fn made_and_taken(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        for i in self.parts.iter().filter(|i| !i.part.retired) {
            let (key, name) = (&i.part.key, &i.part.name);
            let maker = self.orders.iter().find(|o| o.order.makes.as_ref() == Some(key));
            match maker {
                // A new project has only the part that it is all for.
                None if i.part.made && !self.orders.is_empty() => {
                    all.push(of_item(i, format!("No works order makes {name}."), "Add the works order that makes it, or retire the part."))
                }
                Some(o) if !i.part.made => {
                    all.push(of_item(i, format!("{name} is a part to buy, but {} makes it.", o.title()), "In parts.toml, set `made = true` for it. Or remove that order."))
                }
                _ => (),
            }
            let taken = i.needed > NEAR || self.orders.iter().any(|o| o.order.parts.contains_key(key) || o.order.needs.contains_key(key));
            if !taken && !i.part.trial && *key != self.about.root {
                let so = if i.part.made { "" } else { ", so it isn't on the buying list" };
                all.push(of_item(i, format!("No works order takes {name}{so}."), "Add it to the parts of the works order that takes it, or retire it."));
            }
        }
        all
    }

    /// Rules 6 to 8, but for two orders with one file.
    fn print(&self, o: &OrderView) -> Vec<Problem> {
        let mut all: Vec<_> = made_by(o, "is a print").into_iter().collect();
        let uses = self.uses(o);
        for i in uses.iter().filter(|i| i.part.material.is_empty()) {
            all.push(of_order(o, format!("{} is a print, but takes {}, which isn't marked as filament.", o.title(), i.part.name), MATERIAL));
        }
        let mut materials: Vec<&str> = Vec::new();
        for i in uses.iter().filter(|i| !i.part.material.is_empty()) {
            if !materials.iter().any(|m| m.eq_ignore_ascii_case(&i.part.material)) {
                materials.push(&i.part.material);
            }
        }
        if materials.len() > 1 {
            let text = format!("{} prints with more than one material: {}.", o.title(), materials.join(", "));
            all.push(of_order(o, text, "Make an order for each material, or change the filament."));
        }
        // Until it is designed there are no files.
        if self.has_no_files_yet(o) {
            return all;
        }
        let file = o.order.file.as_str();
        if file.is_empty() {
            all.push(of_order(o, format!("{} is a print, but has no print file.", o.title()), "Write the path of its print file in the order's File."));
        }
        if let Some(i) = self.makes(o) {
            if !file.is_empty() && !i.models.iter().any(|m| m.name == file) {
                all.push(of_item(i, format!("{} is printed from {file}, which isn't one of its design files.", i.part.name), DESIGN_FILES));
            }
            if !i.models.iter().any(|m| is_step(Path::new(&m.name)) && !m.parts.is_empty()) {
                let text = format!("{} has no STEP file that names what is printed, so nothing leads from the design to it.", i.part.name);
                all.push(of_item(i, text, "Add the STEP file to the part's `design_files` in parts.toml, with the names in it under `parts`."));
            }
        }
        all
    }

    /// The other half of rule 6. One order may come after the other: the first is tried before the second is made.
    fn same_file(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        let prints: Vec<_> = self.orders.iter().filter(|o| o.order.kind == Some(Kind::Print) && !o.order.file.is_empty()).collect();
        for (n, o) in prints.iter().enumerate() {
            // The trial piece of a design comes first anyway.
            let trial = |x: &OrderView| x.order.makes == o.order.makes && self.makes_trial(x);
            let Some(first) = prints[..n].iter().find(|x| x.order.file == o.order.file && !trial(x)) else { continue };
            if first.order.makes != o.order.makes {
                let text = format!("{} and {} print the same file, but make different parts.", first.title(), o.title());
                all.push(of_order(o, text, "One print file makes one part. Correct the file or the part of one of them."));
            } else if !self.comes_after(o, &first.order.key) && !self.comes_after(first, &o.order.key) {
                let todo = "Make it one order with a quantity. If the first is to be tried before the second, let the second wait for it.";
                all.push(of_order(o, format!("{} and {} print the same file.", first.title(), o.title()), todo));
            }
        }
        all
    }

    fn makes_trial(&self, o: &OrderView) -> bool {
        let Some(part) = o.order.makes.as_deref().filter(|k| self.designed.contains(k)) else { return false };
        self.orders.iter().find(|x| x.order.makes.as_deref() == Some(part)).is_some_and(|x| x.order.key == o.order.key)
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
        if self.has_no_files_yet(o) {
            return all;
        }
        let uses = self.uses(o);
        for i in uses.iter().filter(|i| i.part.made) {
            let todo = "Let an “assemble” order put the two together.";
            all.push(of_order(o, format!("{} solders components, but takes {}, which is made.", o.title(), i.part.name), todo));
        }
        let boards: Vec<_> = uses.iter().filter(|i| i.part.bare_board).map(|i| i.part.name.as_str()).collect();
        match boards[..] {
            [_] => (),
            [] => {
                all.push(of_order(o, format!("{} solders components, but takes no bare board.", o.title()), "Add the bare board to its parts, and mark that part as a bare board."))
            }
            _ => all.push(of_order(o, format!("{} takes more than one bare board: {}.", o.title(), boards.join(", ")), "Make an order for each board.")),
        }
        all.extend(self.soldered(o));
        // One that isn't there is named for itself.
        if let Some(i) = self.makes(o).filter(|i| i.models.iter().all(|m| m.path.is_some() && m.board.is_none())) {
            let todo = "Add the `.kicad_pcb`, or a STEP file with the same name beside it, to the part's `design_files` in parts.toml.";
            all.push(of_item(i, format!("{} has no KiCad board among its design files.", i.part.name), todo));
        }
        all
    }

    /// The other half of rule 10: what is on the board and what the order takes.
    fn soldered(&self, o: &OrderView) -> Vec<Problem> {
        let mut all = Vec::new();
        let Some((i, on_board)) = self.makes(o).and_then(|i| Some((i, i.on_board.as_ref()?))) else { return all };
        let several = on_board.iter().filter(|b| b.parts.len() > 1);
        let unknown: Vec<_> = on_board.iter().filter(|b| b.parts.is_empty()).collect();
        // About the board, so only once if several orders make it.
        if self.orders.iter().find(|x| x.order.makes == o.order.makes).is_some_and(|x| x.order.key == o.order.key) {
            for b in several.clone() {
                let text = format!("On {}, {} can be {}.", i.part.name, a_few(&b.references, ", "), b.parts.iter().map(|k| self.part(k)).collect::<Vec<_>>().join(" or "));
                all.push(of_item(i, text, "Let only one of them have that part number, or fit that value and footprint."));
            }
            if !unknown.is_empty() {
                let each: Vec<_> = unknown
                    .iter()
                    .map(|b| {
                        format!(
                            "{} ({})",
                            a_few(&b.references, ", "),
                            [&b.mpn, &b.value, &b.footprint].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(", ")
                        )
                    })
                    .collect();
                let text = format!("{} has components that are no part on the list: {}.", i.part.name, a_few(&each, "; "));
                all.push(of_item(i, text, "Give the part its part number as on the board, or say which value and footprint it fits."));
            }
        }
        if o.status == Status::Done {
            return all;
        }
        let there = |k: &str| on_board.iter().filter(|b| b.parts == [k]).map(|b| b.references.len()).sum::<usize>() as f64 * o.order.quantity;
        let known = on_board.iter().filter_map(|b| if let [k] = &b.parts[..] { Some(k.as_str()) } else { None });
        // Solder and the like aren't on the board. And what seems not to be may be what nobody knows there.
        let counted = |k: &&str| self.by_key.get(k).is_some_and(|i| !i.part.bare_board && !i.part.made && i.part.unit.is_empty());
        let sure = unknown.is_empty() && several.count() == 0;
        let gone = o.order.parts.keys().map(String::as_str).filter(|k| sure && there(k) == 0.0).filter(counted);
        let differ = known.chain(gone).filter_map(|k| {
            let (takes, has) = (o.order.parts.get(k).copied().unwrap_or(0.0), there(k));
            ((takes - has).abs() > NEAR).then(|| format!("{takes} of {}, not {has}", self.part(k)))
        });
        let differ: Vec<_> = differ.collect();
        if !differ.is_empty() {
            let boards = if o.order.quantity == 1.0 { "the board has".into() } else { format!("its {} boards have", o.order.quantity) };
            all.push(of_order(o, format!("{} doesn't take what {boards}: {}.", o.title(), a_few(&differ, "; ")), "Correct the parts of the order, or the board."));
        }
        all
    }

    /// Rule 11.
    fn makes_nothing(&self, o: &OrderView) -> Vec<Problem> {
        let kind = o.order.kind.map(|k| k.to_string()).unwrap_or_default();
        let mut all = Vec::new();
        if let Some(i) = &o.order.makes {
            all.push(of_order(o, format!("{} is of the kind {kind}, which makes nothing, but it makes {}.", o.title(), self.part(i)), "Give the order another kind."));
        }
        if !o.order.parts.is_empty() {
            let what: Vec<_> = o.order.parts.keys().map(|k| self.part(k)).collect();
            all.push(of_order(o, format!("{} is of the kind {kind}, which uses nothing up, but it takes {}.", o.title(), what.join(", ")), ANOTHER_KIND));
        }
        all
    }

    /// Copies of a file of the design that has changed since, or that were never the same.
    fn copies(&self) -> Vec<Problem> {
        let own = self.parts.iter().filter(|i| !i.part.retired).flat_map(|i| i.models.iter().filter(|m| m.id.is_some()).map(move |m| (i, m)));
        let old = own.filter_map(|(i, m)| Some((i, m, self.disk.outdated.get(Path::new(m.path.as_ref()?))?)));
        old.map(|(i, m, file)| {
            let text = format!("{} has a copy of {}, but the design's {file} is different.", i.part.name, m.name);
            of_item(i, text, "Replace the copy with that file: JobView then links it, and always shows it as it is. Or give the copy another name.")
        })
        .collect()
    }

    /// Names that aren't in the STEP file where they are looked for.
    fn names(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        for i in self.parts.iter().filter(|i| !i.part.retired) {
            for m in i.models.iter().filter(|m| !m.parts.is_empty()) {
                let Some(names) = self.disk.files.get(&m.name).and_then(|f| f.names.as_ref()) else { continue };
                for part in m.parts.iter().filter(|p| !names.iter().any(|n| n.starts_with(p.as_str()))) {
                    let todo = "Correct the name under the part's `design_files` in parts.toml, or in the design.";
                    all.push(of_item(i, format!("{} is “{part}” in {}, but nothing there is called that.", i.part.name, m.name), todo));
                }
            }
        }
        all
    }
}

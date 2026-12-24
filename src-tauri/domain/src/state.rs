//! What a project comes to: how far each part and works order is, what it costs, and what is wrong.

use crate::Project;
use crate::bill::{Line, lines_of, without_circles};
use crate::costs::{Money, costs};
use crate::design::{Disk, ModelView};
use crate::order::{OrderView, Status, in_order_of_work, settle};
use crate::part::{ItemView, PartState};
use crate::purchase::{Purchase, numbered};
use crate::rules::{self, Problem};
use crate::stock::Stock;
use crate::values::NEAR;
use serde::Serialize;
use std::collections::HashSet;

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

impl State {
    pub fn of(p: &Project, disk: &Disk) -> Self {
        let purchases = numbered(&p.purchases);
        let mut orders: Vec<_> = in_order_of_work(p).into_iter().map(|o| OrderView::of(o, disk)).collect();
        let stock = Stock::of(&orders, &purchases);
        let mut items: Vec<_> = p.parts.iter().map(|part| ItemView::of(part, p, disk, &stock)).collect();
        settle(&mut orders, &items, &stock);
        let lines = lines_of(p);
        let costs = costs(&items, &lines, &orders);
        for i in &mut items {
            i.cost = costs[&i.item.key];
        }
        let (lines, circles) = without_circles(lines);
        Self {
            name: p.about.name.clone(),
            root: p.about.root.clone(),
            project: disk.project.clone(),
            design: disk.design.clone(),
            stages: p.about.stages.clone(),
            money: Money::of(&items, &orders, &purchases),
            no_source: items.iter().filter(|i| i.no_source).count(),
            problems: rules::problems(p, disk, &items, &orders, &lines, &circles),
            items,
            lines,
            orders,
            purchases,
        }
    }
}

/// How closely a model means what has this name in its file: more for a longer name. None if it doesn't.
fn closeness(model: &ModelView, name: &str) -> Option<usize> {
    if model.parts.is_empty() {
        return Some(0);
    }
    let fits = model.parts.iter().filter(|p| name.starts_with(p.as_str()));
    fits.map(|p| if p == name { usize::MAX } else { p.len() }).max()
}

impl State {
    /// The part that a name in a file is, such as a body in a STEP file. If several are, the smallest: a print rather
    /// than the assembly it goes into. `is_it`: whether a model is that file.
    pub fn part_called(&self, name: &str, is_it: impl Fn(&ModelView) -> bool) -> Option<&ItemView> {
        let close = |i: &ItemView| i.models.iter().filter(|m| is_it(m)).filter_map(|m| closeness(m, name)).max();
        let all: Vec<_> = self.items.iter().filter(|i| !i.item.retired).filter_map(|i| Some((i, close(i)?))).collect();
        let smallest = all.iter().filter(|(i, _)| {
            let inside = self.all_in(&i.item.key);
            !all.iter().any(|(other, _)| inside.contains(other.item.key.as_str()))
        });
        // The first of those that are equally close.
        smallest.min_by_key(|(_, close)| std::cmp::Reverse(*close)).map(|(i, _)| *i)
    }

    /// The works orders that make a part, in the order of work.
    pub fn makers<'a>(&'a self, part: &'a str) -> impl Iterator<Item = &'a OrderView> {
        self.orders.iter().filter(move |o| o.order.item.as_deref() == Some(part))
    }

    /// How far a part is. None if nothing takes it and nobody bought it, or if it is made but by no works order.
    pub fn progress(&self, part: &ItemView) -> Option<PartState> {
        if part.item.made {
            let all: Vec<_> = self.makers(&part.item.key).map(|o| o.status).collect();
            return match () {
                () if all.is_empty() => None,
                () if all.iter().all(|s| *s == Status::Done) => Some(PartState::Made),
                () if all.iter().any(|s| matches!(s, Status::Started | Status::Done)) => Some(PartState::BeingMade),
                () => Some(PartState::ToMake),
            };
        }
        match () {
            () if part.packs_to_buy > 0.0 => Some(PartState::ToBuy),
            () if part.bought - part.arrived > NEAR => Some(PartState::OnTheWay),
            () if part.arrived > 0.0 => Some(PartState::Here),
            () => None,
        }
    }

    /// Everything that goes into a part, however deep.
    fn all_in<'a>(&'a self, part: &'a str) -> HashSet<&'a str> {
        let (mut all, mut left) = (HashSet::new(), vec![part]);
        while let Some(parent) = left.pop() {
            left.extend(self.lines.iter().filter(|l| l.parent == parent).map(|l| l.child.as_str()).filter(|c| all.insert(*c)));
        }
        all
    }
}

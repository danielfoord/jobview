//! From what somebody clicks in another program to the part or works order that it is.

use crate::state::{ItemView, ModelView, OrderView, PartState, State, Status};
use std::collections::HashSet;
use std::fs::canonicalize;
use std::path::Path;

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
    /// than the assembly it goes into.
    pub fn part_of(&self, file: &Path, name: &str) -> Option<&ItemView> {
        let file = canonicalize(file).ok()?;
        let is_it = |m: &&ModelView| m.path.as_ref().is_some_and(|p| canonicalize(p).is_ok_and(|p| p == file));
        let close = |i: &ItemView| i.models.iter().filter(is_it).filter_map(|m| closeness(m, name)).max();
        let all: Vec<_> = self.items.iter().filter(|i| !i.item.retired).filter_map(|i| Some((i, close(i)?))).collect();
        let smallest = all.iter().filter(|(i, _)| {
            let inside = self.all_in(&i.item.key);
            !all.iter().any(|(other, _)| inside.contains(other.item.key.as_str()))
        });
        // The first of those that are equally close.
        smallest.min_by_key(|(_, close)| std::cmp::Reverse(*close)).map(|(i, _)| *i)
    }

    /// The works order that a file is of, such as the print file on a printer. The first, if there are several.
    pub fn order_of(&self, file: &Path) -> Option<&OrderView> {
        let file = canonicalize(file).ok()?;
        let is_it = |o: &&OrderView| !o.order.source.is_empty() && canonicalize(Path::new(&self.design).join(&o.order.source)).is_ok_and(|p| p == file);
        self.orders.iter().find(is_it)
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
            () if part.bought - part.arrived > crate::NEAR => Some(PartState::OnTheWay),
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

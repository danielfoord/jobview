//! What things cost, and what is still to pay.

use crate::bill::Line;
use crate::order::OrderView;
use crate::part::PartView;
use crate::purchase::Purchase;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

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

impl Money {
    pub(crate) fn of(parts: &[PartView], orders: &[OrderView], purchases: &[Purchase]) -> Self {
        let mut money = Self {
            spent: purchases.iter().filter_map(|p| p.paid).fold(0.0, |a, b| a + b),
            paid_unknown: purchases.iter().filter(|p| p.paid.is_none()).count(),
            undesigned: orders.iter().filter(|o| !o.order.hold.is_empty()).count(),
            ..Self::default()
        };
        for i in parts.iter().filter(|i| i.packs_to_buy > 0.0) {
            match i.price {
                Some(p) => money.to_spend += p * i.packs_to_buy,
                None if i.is_foreign() => money.foreign += 1,
                None => money.unpriced += 1,
            }
        }
        money.spent_complete = money.paid_unknown == 0;
        money.to_spend_complete = money.unpriced == 0 && money.foreign == 0 && money.undesigned == 0;
        money
    }
}

/// Of one of each part.
pub(crate) fn costs(parts: &[PartView], lines: &[Line], orders: &[OrderView]) -> HashMap<String, Cost> {
    // Made things without a finished design.
    let held: HashSet<&str> = orders.iter().filter(|o| !o.order.hold.is_empty()).filter_map(|o| o.order.makes.as_deref()).collect();
    struct Tree<'a> {
        parts: HashMap<&'a str, &'a PartView>,
        inside: HashMap<&'a str, Vec<&'a Line>>,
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
        if !tree.parts.contains_key(key) || path.contains(&key) {
            all.unpriced.insert(key);
            return all;
        }
        if let Some(i) = tree.parts.get(key).filter(|i| !i.part.made) {
            match i.price {
                Some(p) => all.known = p / i.part.pack,
                None if i.is_foreign() => _ = all.foreign.insert(key),
                None => _ = all.unpriced.insert(key),
            }
            return all;
        }
        if tree.held.contains(key) {
            all.undesigned.insert(key);
        }
        path.push(key);
        for l in tree.inside.get(key).into_iter().flatten() {
            let each = sum(&l.child, tree, path);
            all.known += each.known * l.quantity;
            all.unpriced.extend(each.unpriced);
            all.foreign.extend(each.foreign);
            all.undesigned.extend(each.undesigned);
        }
        path.pop();
        all
    }
    let mut tree = Tree { parts: parts.iter().map(|i| (i.part.key.as_str(), i)).collect(), inside: HashMap::new(), held: &held };
    for l in lines {
        tree.inside.entry(&l.parent).or_default().push(l);
    }
    let cost = |s: Sum| Cost { known: s.known, unpriced: s.unpriced.len(), foreign: s.foreign.len(), undesigned: s.undesigned.len() };
    parts.iter().map(|i| (i.part.key.clone(), cost(sum(&i.part.key, &tree, &mut Vec::new())))).collect()
}

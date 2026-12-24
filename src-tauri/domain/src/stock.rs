//! How much of each part is needed, bought, here and taken: what the works orders and the purchases add up to.

use crate::order::{OrderView, Status};
use crate::purchase::Purchase;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct Stock {
    /// By every order together.
    used_up: HashMap<String, f64>,
    /// The most that any one order needs of what isn't used up.
    most: HashMap<String, f64>,
    /// By orders that have begun.
    taken: HashMap<String, f64>,
    bought: HashMap<String, f64>,
    /// Bought or made.
    arrived: HashMap<String, f64>,
    /// The orders that are.
    done: HashSet<String>,
}

fn add(to: &mut HashMap<String, f64>, key: &str, quantity: f64) {
    *to.entry(key.into()).or_default() += quantity;
}

fn get(of: &HashMap<String, f64>, key: &str) -> f64 {
    of.get(key).copied().unwrap_or(0.0)
}

impl Stock {
    pub fn of(orders: &[OrderView], purchases: &[Purchase]) -> Self {
        let mut s = Self::default();
        for o in orders {
            for (k, q) in &o.order.parts {
                add(&mut s.used_up, k, *q);
                if o.has_begun() {
                    add(&mut s.taken, k, *q);
                }
            }
            for (k, q) in &o.order.needs {
                let most = s.most.entry(k.clone()).or_default();
                *most = most.max(*q);
            }
            if o.status == Status::Done {
                s.done.insert(o.order.key.clone());
                if let Some(made) = &o.order.makes {
                    add(&mut s.arrived, made, o.order.quantity);
                }
            }
        }
        for p in purchases {
            add(&mut s.bought, &p.part, p.quantity);
            if p.arrived_on.is_some() {
                add(&mut s.arrived, &p.part, p.quantity);
            }
        }
        s
    }

    pub fn needed(&self, part: &str) -> f64 {
        get(&self.used_up, part).max(get(&self.most, part))
    }

    pub fn bought(&self, part: &str) -> f64 {
        get(&self.bought, part)
    }

    pub fn arrived(&self, part: &str) -> f64 {
        get(&self.arrived, part)
    }

    /// Here and not yet taken by an order.
    pub fn free(&self, part: &str) -> f64 {
        self.arrived(part) - get(&self.taken, part)
    }

    pub fn is_done(&self, order: &str) -> bool {
        self.done.contains(order)
    }
}

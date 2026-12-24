//! What contradicts itself: something that isn't there, or works orders that wait for each other. A change that brings one
//! about is refused.

use super::{List, Problem};
use crate::order::{OrderView, Status};
use crate::values::NEAR;
use std::collections::{HashMap, HashSet};

impl List<'_> {
    /// What is referred to and isn't there.
    pub(super) fn missing(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        let gone = |key: &str| !self.by_key.contains_key(key);
        let about = |key: &str| self.by_key.get(key).map(|i| i.part.key.clone());
        if gone(&self.about.root) {
            all.push(Problem::new(format!("The whole build, `{}`, isn't in the parts list.", self.about.root)));
        }
        for l in self.lines {
            if gone(&l.child) {
                all.push(Problem { part: about(&l.parent), ..Problem::new(format!("{} contains `{}`, which isn't in the parts list.", self.part(&l.parent), l.child)) });
            }
            if gone(&l.parent) {
                all.push(Problem { part: about(&l.child), ..Problem::new(format!("{} goes into `{}`, which isn't in the parts list.", self.part(&l.child), l.parent)) });
            }
        }
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        for o in self.orders {
            let about = |text: String| Problem { order: Some(o.order.key.clone()), ..Problem::new(text) };
            for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| gone(k)) {
                all.push(about(format!("{} needs `{k}`, which isn't in the parts list.", o.title())));
            }
            if let Some(k) = o.order.makes.as_ref().filter(|k| gone(k)) {
                all.push(about(format!("{} makes `{k}`, which isn't in the parts list.", o.title())));
            }
            let retired = |k: &&String| self.by_key.get(k.as_str()).is_some_and(|i| i.part.retired);
            if !o.has_begun() {
                for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(retired) {
                    all.push(about(format!("{} takes {}, which is retired.", o.title(), self.part(k))));
                }
            }
            if !self.about.stages.contains(&o.order.stage) {
                all.push(about(format!("{} is in the stage “{}”, which isn't one of the project's.", o.title(), o.order.stage)));
            }
            for k in o.order.after.iter().filter(|k| !known.contains(k.as_str())) {
                all.push(about(format!("{} waits for the works order `{k}`, which isn't there.", o.title())));
            }
        }
        for i in self.parts.iter().filter(|i| i.part.do_not_order_before.as_deref().is_some_and(|g| !known.contains(g))) {
            let gate = i.part.do_not_order_before.as_deref().unwrap_or_default();
            all.push(Problem { part: Some(i.part.key.clone()), ..Problem::new(format!("{} can only be bought after the works order `{gate}`, which isn't there.", i.part.name)) });
        }
        let bought: std::collections::BTreeSet<&str> = self.purchases.iter().map(|p| p.part.as_str()).filter(|k| gone(k)).collect();
        all.extend(bought.iter().map(|k| Problem::new(format!("You bought `{k}`, which isn't in the parts list."))));
        // From here on in the same order each time.
        all.sort_by(|a, b| (&a.order, &a.part, &a.text).cmp(&(&b.order, &b.part, &b.text)));
        all
    }

    pub(super) fn part_of_itself(&self, circle: &[String]) -> Problem {
        let way: Vec<_> = circle.iter().map(|k| self.part(k)).collect();
        let text = format!("{} is part of itself: {}. The last step is left out, so its cost is too low.", way[0], way.join(" ▸ "));
        Problem { part: circle.first().filter(|k| self.by_key.contains_key(k.as_str())).cloned(), ..Problem::new(text) }
    }

    /// Orders that can never start, even with everything bought: they wait for each other, or too little is made.
    /// Does them one after the other. When that stops, names what is in the way and goes on as if it weren't.
    pub(super) fn stuck(&self) -> Vec<Problem> {
        let begun = |o: &&OrderView| o.has_begun();
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        let mut done: HashSet<&str> = self.orders.iter().filter(begun).map(|o| o.order.key.as_str()).collect();
        let mut left: Vec<&OrderView> = self.orders.iter().filter(|o| !begun(o)).collect();
        // What is free now, and what was ever there: things that aren't used up only have to have been made.
        let made = || self.parts.iter().filter(|i| i.part.made).map(|i| i.part.key.as_str());
        let mut stock: HashMap<&str, f64> = made().map(|k| (k, self.by_key[k].free)).collect();
        let mut ever: HashMap<&str, f64> = made().map(|k| (k, self.by_key[k].arrived)).collect();
        fn finish<'a>(o: &'a OrderView, stock: &mut HashMap<&'a str, f64>, ever: &mut HashMap<&'a str, f64>) {
            for all in [stock, ever] {
                *all.entry(o.order.makes.as_deref().unwrap_or_default()).or_default() += o.order.quantity;
            }
        }
        for o in self.orders.iter().filter(|o| o.status == Status::Started) {
            finish(o, &mut stock, &mut ever);
        }
        let mut all = Vec::new();
        loop {
            // The orders that one waits for, and the parts of which too few are made.
            let blocked = |o: &OrderView, left: &[&OrderView], done: &HashSet<&str>, stock: &HashMap<&str, f64>, ever: &HashMap<&str, f64>| {
                let open = |k: &str| known.contains(k) && !done.contains(k);
                let mut by: Vec<String> = o.order.after.iter().filter(|a| open(a)).cloned().collect();
                let mut short = Vec::new();
                for (k, q, have) in o.order.parts.iter().map(|(k, q)| (k, q, stock)).chain(o.order.needs.iter().map(|(k, q)| (k, q, ever))) {
                    let Some(i) = self.by_key.get(k.as_str()) else { continue };
                    let have = have.get(k.as_str()).copied().unwrap_or(0.0);
                    if !i.part.made {
                        by.extend(i.part.do_not_order_before.iter().filter(|g| open(g)).cloned());
                    } else if have < q - NEAR {
                        let makers: Vec<_> = left.iter().filter(|m| m.order.makes.as_ref() == Some(k)).map(|m| m.order.key.clone()).collect();
                        if makers.is_empty() {
                            short.push((k.clone(), *q, have));
                        }
                        by.extend(makers);
                    }
                }
                (by, short)
            };
            let before = left.len();
            let mut at = 0;
            while let Some(&o) = left.get(at) {
                let (by, short) = blocked(o, &left, &done, &stock, &ever);
                if !by.is_empty() || !short.is_empty() {
                    at += 1;
                    continue;
                }
                for (k, q) in &o.order.parts {
                    stock.entry(k).and_modify(|s| *s -= q);
                }
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.remove(at);
            }
            let Some(&first) = left.first() else { return all };
            if left.len() < before {
                continue;
            }
            let mut path = vec![first];
            let through = loop {
                let last = path[path.len() - 1];
                let (by, short) = blocked(last, &left, &done, &stock, &ever);
                let next = by.first().and_then(|k| left.iter().find(|o| o.order.key == *k));
                let Some(&next) = next else {
                    let text = short.iter().map(|(k, q, have)| format!("{q} of {}, but the works orders leave {}", self.part(k), have.max(0.0))).collect::<Vec<_>>().join("; ");
                    all.push(Problem { order: Some(last.order.key.clone()), soft: true, ..Problem::new(format!("{} can never start: it needs {text}.", last.title())) });
                    break vec![last];
                };
                if let Some(from) = path.iter().position(|o| o.order.key == next.order.key) {
                    let names: Vec<_> = path[from..].iter().chain([&next]).map(|o| o.title()).collect();
                    all.push(Problem {
                        order: Some(next.order.key.clone()),
                        ..Problem::new(format!("These works orders wait for each other, so none can start: {}.", names.join(" ▸ ")))
                    });
                    break path[from..].to_vec();
                }
                path.push(next);
            };
            for o in through {
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.retain(|l| l.order.key != o.order.key);
            }
        }
    }
}

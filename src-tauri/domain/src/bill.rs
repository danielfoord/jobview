//! The bill of materials: what goes into what. Worked out from the works orders, never stored.

use crate::Project;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// What goes into what: worked out from the works orders, never stored.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub parent: String,
    pub child: String,
    pub quantity: f64,
}

/// How many of each part go into one of each made part, with what is made before what is bought: what the works orders that make it take together, for each. A
/// roll that does for all of them is part of the thing. A tool isn't.
pub(crate) fn lines_of(p: &Project) -> Vec<Line> {
    let made: HashSet<&str> = p.parts.iter().filter(|i| i.made).map(|i| i.key.as_str()).collect();
    let shared: HashSet<&str> = p.parts.iter().filter(|i| i.shared).map(|i| i.key.as_str()).collect();
    let mut all = Vec::new();
    for parent in &p.parts {
        let makers: Vec<_> = p.orders.iter().filter(|o| o.makes.as_ref() == Some(&parent.key)).collect();
        let count: f64 = makers.iter().map(|o| o.quantity).sum();
        let mut line = |child: &String, quantity: f64| all.push(Line { parent: parent.key.clone(), child: child.clone(), quantity });
        let mut seen = HashSet::new();
        for child in makers.iter().flat_map(|o| o.parts.keys()).filter(|c| seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.parts.get(child)).sum::<f64>() / count);
        }
        for child in makers.iter().flat_map(|o| o.needs.keys()).filter(|c| shared.contains(c.as_str()) && seen.insert(c.as_str())).collect::<Vec<_>>() {
            line(child, makers.iter().filter_map(|o| o.needs.get(child)).copied().fold(0.0, f64::max));
        }
    }
    // The lines of one part stay together, and in the order of the works orders.
    let place: HashMap<&str, usize> = p.parts.iter().enumerate().map(|(n, i)| (i.key.as_str(), n)).collect();
    all.sort_by_key(|l| (place[l.parent.as_str()], !made.contains(l.child.as_str())));
    all
}

/// Leaves out the lines that would make a part a part of itself, so that whoever follows the lines gets to an end.
/// Also gives the way round of each.
pub(crate) fn without_circles(lines: Vec<Line>) -> (Vec<Line>, Vec<Vec<String>>) {
    fn visit(key: &str, lines: &[Line], under: &HashMap<&str, Vec<usize>>, path: &mut Vec<String>, seen: &mut HashSet<String>, bad: &mut Vec<(usize, Vec<String>)>) {
        path.push(key.into());
        for &n in under.get(key).into_iter().flatten() {
            let child = &lines[n].child;
            if let Some(from) = path.iter().position(|p| p == child) {
                bad.push((n, path[from..].iter().chain([child]).cloned().collect()));
            } else if !seen.contains(child) {
                visit(child, lines, under, path, seen, bad);
            }
        }
        path.pop();
        seen.insert(key.into());
    }
    let mut under: HashMap<&str, Vec<usize>> = HashMap::new();
    for (n, l) in lines.iter().enumerate() {
        under.entry(&l.parent).or_default().push(n);
    }
    let (mut seen, mut bad) = (HashSet::new(), Vec::new());
    for l in &lines {
        if !seen.contains(&l.parent) {
            visit(&l.parent, &lines, &under, &mut Vec::new(), &mut seen, &mut bad);
        }
    }
    let out: HashSet<usize> = bad.iter().map(|(n, _)| *n).collect();
    let circles = bad.into_iter().map(|(_, circle)| circle).collect();
    (lines.into_iter().enumerate().filter(|(n, _)| !out.contains(n)).map(|(_, l)| l).collect(), circles)
}

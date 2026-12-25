//! A project: everything needed to make one thing.

use crate::changes::{Res, filled};
use crate::check::Printer;
use crate::design::ModelFile;
use crate::designing::Design;
use crate::order::Order;
use crate::part::Part;
use crate::purchase::Purchase;
use crate::values::new_key;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// `jobview.toml`
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub format: i64,
    pub name: String,
    /// The part that is the whole build.
    pub root: String,
    /// In the order of work.
    pub stages: Vec<String>,
    /// The highest number that a works order ever had, so that none is used again.
    #[serde(default)]
    pub last_order: i64,
    /// None if nobody said what it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer: Option<Printer>,
}

/// All that is kept. What it comes to is worked out: `State`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    pub about: About,
    pub parts: Vec<Part>,
    /// By number.
    pub orders: Vec<Order>,
    pub purchases: Vec<Purchase>,
    /// By part.
    pub models: IndexMap<String, Vec<ModelFile>>,
    /// By part.
    pub designs: Vec<Design>,
}

impl Project {
    /// One with nothing in it yet but the thing that is to be made.
    pub fn start(name: &str, stages: &[String]) -> Res<Self> {
        let name = filled(name, "The name")?;
        let mut all: Vec<String> = Vec::new();
        for s in stages.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            if all.iter().any(|x| x.eq_ignore_ascii_case(s)) {
                return Err(format!("The stage “{s}” is there twice."));
            }
            all.push(s.into());
        }
        let last = all.last().ok_or("A project needs at least one stage.")?.clone();
        let root = Part { key: new_key(&name, &HashSet::new()), name: name.clone(), made: true, category: last, pack: 1.0, ..Default::default() };
        let about = About { name, root: root.key.clone(), stages: all, ..Default::default() };
        Ok(Self { about, parts: vec![root], ..Default::default() })
    }
}

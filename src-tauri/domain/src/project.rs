//! A project: everything needed to make one thing.

use crate::design::ModelFile;
use crate::order::Order;
use crate::part::Part;
use crate::purchase::Purchase;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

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
}

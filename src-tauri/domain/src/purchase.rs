//! What was bought, for how much, and when it came.

use crate::values::{above_zero, date, ids, key, maybe_amount, one, some_date};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purchase {
    /// Worked out from the rest, for the pages. Not in the file.
    #[serde(default, skip_deserializing)]
    pub id: i64,
    #[serde(rename = "part", deserialize_with = "key")]
    pub item: String,
    /// Of the parts, not of the packs.
    #[serde(default = "one", rename = "quantity", deserialize_with = "above_zero")]
    pub qty: f64,
    /// Pounds, for all of them together. None means unknown.
    #[serde(default, deserialize_with = "maybe_amount")]
    pub paid: Option<f64>,
    #[serde(default, rename = "shop")]
    pub supplier: String,
    #[serde(deserialize_with = "date")]
    pub ordered_on: String,
    #[serde(default, deserialize_with = "some_date")]
    pub arrived_on: Option<String>,
}

/// By date, each with a number for the pages.
pub(crate) fn numbered(all: &[Purchase]) -> Vec<Purchase> {
    let mut all: Vec<Purchase> = all.iter().zip(ids("purchase", all)).map(|(p, id)| Purchase { id, ..p.clone() }).collect();
    all.sort_by(|a, b| a.ordered_on.cmp(&b.ordered_on));
    all
}

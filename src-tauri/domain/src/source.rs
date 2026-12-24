//! Where each bought part can be bought: shops, links, and prices as they were quoted.
//!
//! The first source of a part is the one it is bought from: its price goes into the totals, if it is in pounds.

use crate::part::{Part, PartView, Search};
use crate::values::{POUNDS, currency, ids, link, maybe_amount, maybe_date, pounds};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Worked out from the rest, for the pages. Not in the file.
    #[serde(default, skip_deserializing)]
    pub id: i64,
    #[serde(default)]
    pub shop: String,
    #[serde(default, deserialize_with = "link")]
    pub url: String,
    /// For one pack, as quoted. None means unknown.
    #[serde(default, deserialize_with = "maybe_amount")]
    pub price: Option<f64>,
    /// Three letters. Pounds if left out. Nothing is ever converted.
    #[serde(default = "pounds", deserialize_with = "currency")]
    pub currency: String,
    #[serde(default, deserialize_with = "maybe_date")]
    pub checked_on: String,
}

/// To a shop or a page.
pub fn leads_somewhere(s: &Source) -> bool {
    !s.shop.is_empty() || !s.url.is_empty()
}

/// `Shop, 12.50 USD, https://…`
impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let all = [self.shop.clone(), self.price.map(|p| quoted(p, &self.currency)).unwrap_or_default(), self.url.clone()];
        f.write_str(&all.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "))
    }
}

/// How far a bought part is from being found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sourcing {
    /// Somebody's page.
    Found,
    /// A shop, but no link.
    NoLink,
    /// Neither a shop nor a link.
    NoShop,
    /// Neither, and the user looked.
    NothingFound,
}

impl PartView {
    /// For a spreadsheet: what is missing about where to buy it.
    pub fn sourcing_text(&self) -> String {
        match (self.sourcing, &self.searched) {
            (Some(Sourcing::NothingFound), Some(s)) => format!("Searched on {}, nothing found. {}", s.on, s.note).trim_end().into(),
            (Some(Sourcing::NoShop), _) => "No source".into(),
            (Some(Sourcing::NoLink), _) => "No link".into(),
            _ => String::new(),
        }
    }
}

/// What the pages and the MCP server show of a part's sources. The part itself is left without them.
pub(crate) fn of(part: &mut Part) -> (Vec<Source>, Option<Sourcing>, Option<Search>) {
    let kept = std::mem::take(&mut part.sources);
    let searched = part.searched.take();
    if part.made {
        return (vec![], None, None);
    }
    let sources: Vec<_> = ids("source", &kept).into_iter().zip(kept).map(|(id, s)| Source { id, ..s }).collect();
    let searched = searched.filter(|_| !sources.iter().any(leads_somewhere));
    let sourcing = match () {
        () if sources.iter().any(|s| !s.url.is_empty()) => Sourcing::Found,
        () if sources.iter().any(leads_somewhere) => Sourcing::NoLink,
        () if searched.is_some() => Sourcing::NothingFound,
        () => Sourcing::NoShop,
    };
    (sources, Some(sourcing), searched)
}

/// `12.50 USD`, or `£12.50`.
pub fn quoted(price: f64, currency: &str) -> String {
    let digits = if price > 0.0 && price < 1.0 { 4 } else { 2 };
    if currency == POUNDS { format!("£{price:.digits$}") } else { format!("{price:.digits$} {currency}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_reads_as_it_was_given() {
        assert_eq!((quoted(12.5, "GBP"), quoted(12.5, "USD"), quoted(0.0123, "EUR")), ("£12.50".into(), "12.50 USD".into(), "0.0123 EUR".into()));
        let source = Source { shop: "Shop".into(), currency: "USD".into(), price: Some(2.0), ..Default::default() };
        assert_eq!(source.to_string(), "Shop, 2.00 USD");
    }
}

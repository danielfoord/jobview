//! Where each bought part can be bought: shops, links, and prices as they were quoted.
//!
//! The first source of a part is the one it is bought from: its price goes into the totals, if it is in pounds.

use super::*;

fn leads_somewhere(s: &Source) -> bool {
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

impl ItemView {
    /// For a spreadsheet: what is missing about where to buy it.
    pub(super) fn sourcing_text(&self) -> String {
        match (self.sourcing, &self.searched) {
            (Some(Sourcing::NothingFound), Some(s)) => format!("Searched on {}, nothing found. {}", s.on, s.note).trim_end().into(),
            (Some(Sourcing::NoShop), _) => "No source".into(),
            (Some(Sourcing::NoLink), _) => "No link".into(),
            _ => String::new(),
        }
    }
}

/// What the pages and the MCP server show of a part's sources. The part itself is left without them.
pub(super) fn of(item: &mut Part) -> (Vec<Source>, Option<Sourcing>, Option<Search>) {
    let kept = std::mem::take(&mut item.sources);
    let searched = item.searched.take();
    if item.made {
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

/// A source as the user gives it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub shop: String,
    pub url: String,
    pub price: Option<f64>,
    /// Pounds if left out.
    #[serde(default)]
    pub currency: String,
}

impl Quote {
    fn code(&self) -> String {
        let code = self.currency.trim();
        if code.is_empty() { POUNDS.into() } else { code.to_ascii_uppercase() }
    }
}

/// `12.50 USD`, or `£12.50`.
pub fn quoted(price: f64, currency: &str) -> String {
    let digits = if price > 0.0 && price < 1.0 { 4 } else { 2 };
    if currency == POUNDS { format!("£{price:.digits$}") } else { format!("{price:.digits$} {currency}") }
}

fn place(part: &Part, id: i64) -> Res<usize> {
    ids("source", &part.sources).iter().position(|x| *x == id).ok_or_else(|| "That source isn't there any more.".into())
}

/// Changes a source, or adds one if `id` is None. One without anything in it is taken off.
pub(super) fn save(part: &mut Part, id: Option<i64>, quote: Quote, first: bool) -> Res<()> {
    let (shop, url) = (quote.shop.trim().to_string(), quote.url.trim().to_string());
    let currency = quote.code();
    if !url.is_empty() && !project::is_link(&url) {
        return Err("The link must start with https:// and have no spaces.".into());
    }
    if !project::is_currency(&currency) {
        return Err("Give the currency as three letters, such as USD.".into());
    }
    let price = amount(quote.price)?;
    if shop.is_empty() && url.is_empty() && price.is_none() {
        return id.map_or_else(|| Err("Give a shop, a link or a price.".into()), |id| take_off(part, id));
    }
    let source = Source { id: 0, shop, url, price, currency, checked_on: today() };
    if leads_somewhere(&source) {
        part.searched = None;
    }
    let mut at = part.sources.len();
    if let Some(id) = id {
        at = place(part, id)?;
        part.sources[at] = source;
    } else {
        // An empty one was a price taken away. It mustn't stay the first.
        part.sources.retain(|s| leads_somewhere(s) || s.price.is_some());
        at = at.min(part.sources.len());
        part.sources.push(source);
    }
    if first {
        part.sources[..=at].rotate_right(1);
    }
    Ok(())
}

pub(super) fn take_off(part: &mut Part, id: i64) -> Res<()> {
    let at = place(part, id)?;
    part.sources.remove(at);
    Ok(())
}

pub(super) fn prefer(part: &mut Part, id: i64) -> Res<()> {
    let at = place(part, id)?;
    part.sources[..=at].rotate_right(1);
    Ok(())
}

/// Every price was for something else, such as another size of pack. The shops and links stay. Says whether there was one.
pub(super) fn forget_prices(part: &mut Part) -> bool {
    let had = part.sources.iter().any(|s| s.price.is_some());
    part.sources.iter_mut().for_each(|s| s.price = None);
    had
}

/// Notes that somebody looked for a part and found nothing. None takes that back.
pub(super) fn searched(part: &mut Part, note: Option<String>) -> Res<()> {
    if note.is_some() && part.sources.iter().any(leads_somewhere) {
        return Err(format!("{} has a source. Remove that first.", part.name));
    }
    part.searched = note.map(|note| Search { note: note.trim().into(), on: today() });
    Ok(())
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

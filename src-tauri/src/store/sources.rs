//! Changing where a part can be bought. What its sources come to is in the library: `project/src/sources.rs`.

use super::*;
use crate::project::leads_somewhere;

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

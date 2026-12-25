//! Where a part can be bought, and what was bought.

use super::Res;
use super::meant::part_mut;
use crate::part::{Part, PartView, Search};
use crate::purchase::Purchase;
use crate::source::{Source, leads_somewhere};
use crate::values::{POUNDS, ids, is_currency, is_date, is_link};
use crate::{Project, State};
use serde::Deserialize;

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

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bought {
    pub part: String,
    pub packs: f64,
    /// For all the packs together. None means unknown.
    pub paid: Option<f64>,
    pub shop: String,
}

/// One that somebody means to buy.
pub(crate) fn bought_part<'a>(p: &'a mut Project, now: &State, key: &str) -> Res<&'a mut Part> {
    let fits = |i: &&PartView| i.part.key == key && !i.part.made;
    now.parts.iter().find(fits).ok_or("There is no such bought part.")?;
    part_mut(p, key)
}

/// Of the source it is bought from, in pounds.
pub(crate) fn set_price(part: &mut Part, price: Option<f64>, shop: String, url: String, today: &str) -> Res<()> {
    let first = ids("source", &part.sources).first().copied();
    save_source(part, first, Quote { shop, url, price, currency: POUNDS.into() }, false, today)
}

fn place(part: &Part, id: i64) -> Res<usize> {
    ids("source", &part.sources).iter().position(|x| *x == id).ok_or_else(|| "That source isn't there any more.".into())
}

/// Changes a source, or adds one if `id` is None. One without anything in it is taken off.
pub(crate) fn save_source(part: &mut Part, id: Option<i64>, quote: Quote, first: bool, today: &str) -> Res<()> {
    let (shop, url) = (quote.shop.trim().to_string(), quote.url.trim().to_string());
    let currency = quote.code();
    if !url.is_empty() && !is_link(&url) {
        return Err("The link must start with https:// and have no spaces.".into());
    }
    if !is_currency(&currency) {
        return Err("Give the currency as three letters, such as USD.".into());
    }
    let price = amount(quote.price)?;
    if shop.is_empty() && url.is_empty() && price.is_none() {
        return id.map_or_else(|| Err("Give a shop, a link or a price.".into()), |id| drop_source(part, id));
    }
    let source = Source { id: 0, shop, url, price, currency, checked_on: today.into() };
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

pub(crate) fn drop_source(part: &mut Part, id: i64) -> Res<()> {
    let at = place(part, id)?;
    part.sources.remove(at);
    Ok(())
}

pub(crate) fn prefer(part: &mut Part, id: i64) -> Res<()> {
    let at = place(part, id)?;
    part.sources[..=at].rotate_right(1);
    Ok(())
}

/// Every price was for something else, such as another size of pack. The shops and links stay. Says whether there was one.
pub(crate) fn forget_prices(part: &mut Part) -> bool {
    let had = part.sources.iter().any(|s| s.price.is_some());
    part.sources.iter_mut().for_each(|s| s.price = None);
    had
}

/// Notes that somebody looked for a part and found nothing. None takes that back.
pub(crate) fn searched(part: &mut Part, note: Option<String>, today: &str) -> Res<()> {
    if note.is_some() && part.sources.iter().any(leads_somewhere) {
        return Err(format!("{} has a source. Remove that first.", part.name));
    }
    part.searched = note.map(|note| Search { note: note.trim().into(), on: today.into() });
    Ok(())
}

pub(crate) fn buy(p: &mut Project, now: &State, lines: Vec<Bought>, date: String, arrived: bool) -> Res<()> {
    if lines.is_empty() {
        return Err("What did you buy?".into());
    }
    let date = day(date)?;
    for l in lines {
        let part = bought_part(p, now, &l.part)?;
        if !(l.packs.is_finite() && l.packs > 0.0) {
            return Err(format!("How many did you buy of {}?", part.name));
        }
        let quantity = l.packs * part.pack;
        let (paid, shop) = (amount(l.paid)?, l.shop.trim().to_string());
        p.purchases.push(Purchase { id: 0, part: l.part, quantity, paid, shop, ordered_on: date.clone(), arrived_on: arrived.then(|| date.clone()) });
    }
    Ok(())
}

pub(crate) fn arrive(p: &mut Project, which: Vec<i64>, date: String) -> Res<()> {
    let date = day(date)?;
    let all = ids("purchase", &p.purchases);
    for id in which {
        let at = all.iter().position(|x| *x == id).filter(|n| p.purchases[*n].arrived_on.is_none()).ok_or("That purchase isn't on its way.")?;
        p.purchases[at].arrived_on = Some(date.clone());
    }
    Ok(())
}

/// Takes a purchase entered by mistake off the list.
pub(crate) fn unbuy(p: &mut Project, id: i64) -> Res<()> {
    let at = ids("purchase", &p.purchases).iter().position(|x| *x == id).ok_or("There is no such purchase.")?;
    p.purchases.remove(at);
    Ok(())
}

fn amount(v: Option<f64>) -> Res<Option<f64>> {
    if v.is_none_or(|v| v.is_finite() && v >= 0.0) { Ok(v) } else { Err("That isn't an amount of money.".into()) }
}

fn day(text: String) -> Res<String> {
    if is_date(&text) { Ok(text) } else { Err("That isn't a date.".into()) }
}

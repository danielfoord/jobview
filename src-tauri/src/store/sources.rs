//! Where each bought part can be bought: shops, links, and prices as they were quoted.
//!
//! The first source of a part is the one it is bought from: its price goes into the totals, if it is in pounds. The
//! parts list can come with a source for a part. Once the user changes, adds or removes a source of that part, the
//! user's own list of its sources counts instead, and a newer parts list doesn't touch it.

use super::*;

pub const POUNDS: &str = "GBP";

/// `price` had room for one shop a part, in pounds. Each of its rows becomes the part's only source.
pub(super) const MIGRATION: &str = "
    CREATE TABLE source (id INTEGER PRIMARY KEY AUTOINCREMENT, item TEXT NOT NULL, place INTEGER NOT NULL, shop TEXT NOT NULL, url TEXT NOT NULL,
        price REAL, currency TEXT NOT NULL, checked_on TEXT NOT NULL);
    -- Parts whose sources are the user's own, even if none is left. The others have the one of the parts list.
    CREATE TABLE sourced (item TEXT PRIMARY KEY);
    -- Parts that the user looked for without finding them.
    CREATE TABLE searched (item TEXT PRIMARY KEY, note TEXT NOT NULL, searched_on TEXT NOT NULL);
    INSERT INTO source (item, place, shop, url, price, currency, checked_on) SELECT item, 0, supplier, url, price, 'GBP', set_on FROM price ORDER BY rowid;
    INSERT INTO sourced SELECT item FROM price;
    DROP TABLE price;
";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    /// 0 for the one that came with the parts list.
    pub id: i64,
    pub shop: String,
    pub url: String,
    /// For one pack, as quoted. None means unknown.
    pub price: Option<f64>,
    /// Three letters, such as GBP. Nothing is ever converted.
    pub currency: String,
    pub checked_on: String,
}

impl Source {
    /// Says where to go, not only what it costs.
    fn leads_somewhere(&self) -> bool {
        !self.shop.is_empty() || !self.url.is_empty()
    }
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Search {
    pub note: String,
    pub on: String,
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

/// What the user said about sources, by part.
pub(super) struct Kept {
    sources: HashMap<String, Vec<Source>>,
    own: HashSet<String>,
    searched: HashMap<String, Search>,
}

impl Kept {
    pub fn read(db: &Connection) -> Res<Self> {
        let mut sources: HashMap<String, Vec<Source>> = HashMap::new();
        let all = rows(db, "SELECT item, id, shop, url, price, currency, checked_on FROM source ORDER BY place, id", |r| {
            Ok((r.get::<_, String>(0)?, Source { id: r.get(1)?, shop: r.get(2)?, url: r.get(3)?, price: r.get(4)?, currency: r.get(5)?, checked_on: r.get(6)? }))
        })?;
        for (item, source) in all {
            sources.entry(item).or_default().push(source);
        }
        let own = rows(db, "SELECT item FROM sourced", |r| r.get(0))?.into_iter().collect();
        let searched = rows(db, "SELECT item, note, searched_on FROM searched", |r| Ok((r.get(0)?, Search { note: r.get(1)?, on: r.get(2)? })))?;
        Ok(Self { sources, own, searched: searched.into_iter().collect() })
    }

    /// A part's sources. Its own fields then say what the first of them does, with a price only if that is in pounds.
    pub fn of(&mut self, item: &mut Item) -> (Vec<Source>, Option<Sourcing>, Option<Search>) {
        if item.made {
            return (vec![], None, None);
        }
        let listed = Source { id: 0, shop: item.supplier.clone(), url: item.url.clone(), price: item.price, currency: POUNDS.into(), checked_on: item.price_date.clone() };
        let sources = if self.own.contains(&item.key) {
            self.sources.remove(&item.key).unwrap_or_default()
        } else if listed.leads_somewhere() || listed.price.is_some() {
            vec![listed]
        } else {
            vec![]
        };
        let first = sources.first();
        item.price = first.filter(|s| s.currency == POUNDS).and_then(|s| s.price);
        item.supplier = first.map(|s| s.shop.clone()).unwrap_or_default();
        item.url = first.map(|s| s.url.clone()).unwrap_or_default();
        item.price_date = first.map(|s| s.checked_on.clone()).unwrap_or_default();
        // A newer parts list can bring what the user didn't find.
        let searched = self.searched.remove(&item.key).filter(|_| !sources.iter().any(Source::leads_somewhere));
        let sourcing = match () {
            () if sources.iter().any(|s| !s.url.is_empty()) => Sourcing::Found,
            () if sources.iter().any(Source::leads_somewhere) => Sourcing::NoLink,
            () if searched.is_some() => Sourcing::NothingFound,
            () => Sourcing::NoShop,
        };
        (sources, Some(sourcing), searched)
    }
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

/// `Shop, 12.50 USD`, for the history.
impl std::fmt::Display for Quote {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let shop = if self.shop.trim().is_empty() { "shop not named" } else { self.shop.trim() };
        let price = self.price.map_or("price unknown".into(), |p| quoted(p, &self.code()));
        write!(f, "{shop}, {price}")
    }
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

/// From now on the user's own list counts. Gives the id there of the source that `id` means.
fn take_over(tx: &Transaction, item: &str, sources: &[Source], id: i64) -> Res<i64> {
    let mut id = id;
    if tx.execute("INSERT OR IGNORE INTO sourced VALUES (?1)", [item]).map_err(sql)? == 1 {
        for s in sources {
            tx.execute(
                "INSERT INTO source (item, place, shop, url, price, currency, checked_on) VALUES (?1, 0, ?2, ?3, ?4, ?5, ?6)",
                params![item, s.shop, s.url, s.price, s.currency, s.checked_on],
            )
            .map_err(sql)?;
            if s.id == id {
                id = tx.last_insert_rowid();
            }
        }
    }
    Ok(id)
}

const GONE: &str = "That source isn't there any more.";

/// Changes a source, or adds one if `id` is None. One without anything in it is taken off.
pub(super) fn save(tx: &Transaction, item: &str, sources: &[Source], id: Option<i64>, quote: Quote, first: bool) -> Res<()> {
    let (shop, url) = (quote.shop.trim(), quote.url.trim());
    let currency = quote.code();
    if !url.is_empty() && !url.starts_with("https://") {
        return Err("The link must start with https://".into());
    }
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("Give the currency as three letters, such as USD.".into());
    }
    let price = amount(quote.price)?;
    if shop.is_empty() && url.is_empty() && price.is_none() {
        return id.map_or_else(|| Err("Give a shop, a link or a price.".into()), |id| take_off(tx, item, sources, id));
    }
    let mut at = take_over(tx, item, sources, id.unwrap_or_default())?;
    if id.is_some() {
        let text = "UPDATE source SET shop = ?3, url = ?4, price = ?5, currency = ?6, checked_on = date('now', 'localtime') WHERE id = ?1 AND item = ?2";
        if tx.execute(text, params![at, item, shop, url, price, currency]).map_err(sql)? != 1 {
            return Err(GONE.into());
        }
    } else {
        // An empty one was a price taken away. It mustn't stay the first.
        tx.execute("DELETE FROM source WHERE item = ?1 AND shop = '' AND url = '' AND price IS NULL", [item]).map_err(sql)?;
        tx.execute(
            "INSERT INTO source (item, place, shop, url, price, currency, checked_on)
             SELECT ?1, coalesce(max(place) + 1, 0), ?2, ?3, ?4, ?5, date('now', 'localtime') FROM source WHERE item = ?1",
            params![item, shop, url, price, currency],
        )
        .map_err(sql)?;
        at = tx.last_insert_rowid();
    }
    if first {
        to_front(tx, item, at)?;
    }
    if !(shop.is_empty() && url.is_empty()) {
        tx.execute("DELETE FROM searched WHERE item = ?1", [item]).map_err(sql)?;
    }
    Ok(())
}

pub(super) fn remove(tx: &Transaction, i: &ItemView, id: i64) -> Res<()> {
    take_off(tx, &i.item.key, &i.sources, id)
}

fn take_off(tx: &Transaction, item: &str, sources: &[Source], id: i64) -> Res<()> {
    let id = take_over(tx, item, sources, id)?;
    if tx.execute("DELETE FROM source WHERE id = ?1 AND item = ?2", params![id, item]).map_err(sql)? == 1 { Ok(()) } else { Err(GONE.into()) }
}

fn to_front(tx: &Transaction, item: &str, id: i64) -> Res<()> {
    let text = "UPDATE source SET place = (SELECT min(place) - 1 FROM source WHERE item = ?2) WHERE id = ?1 AND item = ?2";
    if tx.execute(text, params![id, item]).map_err(sql)? == 1 { Ok(()) } else { Err(GONE.into()) }
}

pub(super) fn prefer(tx: &Transaction, i: &ItemView, id: i64) -> Res<()> {
    let id = take_over(tx, &i.item.key, &i.sources, id)?;
    to_front(tx, &i.item.key, id)
}

/// Every price was for something else, such as another size of pack. The shops and links stay. Says whether there was one.
pub(super) fn forget_prices(tx: &Transaction, i: &ItemView) -> Res<bool> {
    if i.sources.iter().all(|s| s.price.is_none()) {
        return Ok(false);
    }
    take_over(tx, &i.item.key, &i.sources, 0)?;
    tx.execute("UPDATE source SET price = NULL WHERE item = ?1", [&i.item.key]).map_err(sql)?;
    Ok(true)
}

/// Notes that the user looked for a part and found nothing. None takes that back.
pub(super) fn searched(tx: &Transaction, i: &ItemView, note: Option<String>) -> Res<()> {
    let Some(note) = note else {
        tx.execute("DELETE FROM searched WHERE item = ?1", [&i.item.key]).map_err(sql)?;
        return Ok(());
    };
    if i.sources.iter().any(Source::leads_somewhere) {
        return Err(format!("{} has a source. Remove that first.", i.item.name));
    }
    let text = "INSERT INTO searched VALUES (?1, ?2, date('now', 'localtime')) ON CONFLICT (item) DO UPDATE SET note = excluded.note, searched_on = excluded.searched_on";
    tx.execute(text, params![i.item.key, note.trim()]).map_err(sql)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The database as it was before there could be several sources.
    fn older() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        let at = MIGRATIONS.iter().position(|m| *m == MIGRATION).unwrap();
        for step in &MIGRATIONS[..at] {
            db.execute_batch(step).unwrap();
        }
        db.pragma_update(None, "user_version", at as i64).unwrap();
        db
    }

    #[test]
    fn every_price_shop_link_and_date_reads_the_same_afterwards() {
        type Row = (Option<f64>, String, String, String);
        let mut db = older();
        let plan = crate::project().unwrap();
        let tx = db.transaction().unwrap();
        for (key, row) in &rows_of(&plan) {
            put(&tx, key, Some(row)).unwrap();
        }
        tx.commit().unwrap();
        let mut bought = plan.items.iter().filter(|i| !i.made);
        let priced: Vec<_> = bought.clone().filter(|i| i.price.is_some() && !i.url.is_empty()).take(2).collect();
        let others: Vec<_> = bought.by_ref().filter(|i| i.price.is_none() && i.supplier.is_empty()).take(5).collect();
        let saved: Vec<(&str, Option<f64>, &str, &str, &str)> = vec![
            // Over what the parts list says, and a price of the list that was taken away.
            (&priced[0].key, Some(12.345), "Shop A", "https://example.com/a?b=1&c=ü", "2026-01-02"),
            (&priced[1].key, None, "", "", "2026-01-03"),
            (&others[0].key, None, "Shop B", "", "2026-01-04"),
            (&others[1].key, None, "Shop C", "https://example.com/c", "2026-01-05"),
            (&others[2].key, Some(0.0), "", "", "2026-01-06"),
            (&others[3].key, Some(0.0123), " Shop D ", "https://example.com/d", "2026-01-07"),
            // Of a part that is gone.
            ("gone", Some(1.0), "Shop E", "", "2026-01-08"),
        ];
        for (item, price, shop, url, on) in &saved {
            db.execute("INSERT INTO price VALUES (?1, ?2, ?3, ?4, ?5)", params![item, price, shop, url, on]).unwrap();
        }
        // What the app showed: the saved row if there was one, else what the list says.
        let before: HashMap<String, Row> = plan
            .items
            .iter()
            .map(|i| match saved.iter().find(|s| s.0 == i.key) {
                Some((_, price, shop, url, on)) => (i.key.clone(), (*price, shop.to_string(), url.to_string(), on.to_string())),
                None => (i.key.clone(), (i.price, i.supplier.clone(), i.url.clone(), i.price_date.clone())),
            })
            .collect();

        let store = Store::with(db, None).unwrap();
        let state = store.state().unwrap();
        assert_eq!(state.items.len(), before.len());
        for i in &state.items {
            let now: Row = (i.item.price, i.item.supplier.clone(), i.item.url.clone(), i.item.price_date.clone());
            assert_eq!(now, before[&i.item.key], "{}", i.item.key);
            assert!(i.sources.len() <= 1 && i.sources.iter().all(|s| s.currency == POUNDS), "{}", i.item.key);
        }
        let kept: i64 = store.db().query_row("SELECT count(*) FROM source WHERE item = 'gone' AND price = 1 AND shop = 'Shop E'", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 1, "it is there if the part comes back");
        assert_eq!(state.money.foreign, 0);
    }

    #[test]
    fn a_quote_reads_as_it_was_given() {
        assert_eq!((quoted(12.5, "GBP"), quoted(12.5, "USD"), quoted(0.0123, "EUR")), ("£12.50".into(), "12.50 USD".into(), "0.0123 EUR".into()));
        let quote = Quote { shop: " Shop ".into(), currency: "usd".into(), ..Default::default() };
        assert_eq!(quote.to_string(), "Shop, price unknown");
    }
}

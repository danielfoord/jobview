//! The database: the plan as last read, and what has been bought, made and ticked off since.

use crate::plan::{Item, Line, Order, Snapshot};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

type Res<T> = Result<T, String>;
const NEAR: f64 = 1e-6;

/// Each entry takes the database from one version to the next. Never change one that has been used.
const MIGRATIONS: &[&str] = &["
    -- From the plan. Replaced when the plan changes.
    CREATE TABLE plan (id INTEGER PRIMARY KEY CHECK (id = 1), text TEXT NOT NULL);
    CREATE TABLE item (key TEXT PRIMARY KEY, seq INTEGER NOT NULL, data TEXT NOT NULL);
    CREATE TABLE line (parent TEXT NOT NULL, child TEXT NOT NULL, qty REAL NOT NULL, PRIMARY KEY (parent, child));
    CREATE TABLE works_order (key TEXT PRIMARY KEY, seq INTEGER NOT NULL, current INTEGER NOT NULL, data TEXT NOT NULL);
    -- The user's own. Never replaced.
    CREATE TABLE order_number (number INTEGER PRIMARY KEY AUTOINCREMENT, key TEXT NOT NULL UNIQUE);
    CREATE TABLE order_state (key TEXT PRIMARY KEY, status TEXT NOT NULL CHECK (status IN ('open', 'started', 'done')),
        started_on TEXT, done_on TEXT, note TEXT NOT NULL DEFAULT '');
    CREATE TABLE step_done (key TEXT NOT NULL, step TEXT NOT NULL, PRIMARY KEY (key, step));
    CREATE TABLE price (item TEXT PRIMARY KEY, price REAL, supplier TEXT NOT NULL, url TEXT NOT NULL, set_on TEXT NOT NULL);
    CREATE TABLE purchase (id INTEGER PRIMARY KEY, item TEXT NOT NULL, qty REAL NOT NULL CHECK (qty > 0), paid REAL CHECK (paid >= 0),
        supplier TEXT NOT NULL, ordered_on TEXT NOT NULL, arrived_on TEXT);
"];

pub struct Store {
    db: Connection,
}

#[derive(Debug, Serialize)]
pub struct State {
    pub name: String,
    pub root: String,
    pub tracker: String,
    pub commit: String,
    pub stages: Vec<String>,
    pub items: Vec<ItemView>,
    pub lines: Vec<Line>,
    pub orders: Vec<OrderView>,
    pub purchases: Vec<Purchase>,
    pub money: Money,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Money {
    pub spent: f64,
    /// Purchases recorded without what they cost.
    pub paid_unknown: usize,
    pub to_spend: f64,
    /// Parts still to buy that have no price.
    pub unpriced: usize,
}

#[derive(Debug, Serialize)]
pub struct ItemView {
    #[serde(flatten)]
    pub item: Item,
    /// By every order together. For what isn't used up, the most any one needs.
    pub needed: f64,
    pub bought: f64,
    pub arrived: f64,
    /// Here and not yet taken by an order.
    pub free: f64,
    pub packs_to_buy: f64,
    /// Its gate is finished, or it has none.
    pub released: bool,
    pub cost: Cost,
    /// No longer in the plan, but bought.
    pub dropped: bool,
}

/// Of one. Bought parts count as the share of a pack that is used.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Cost {
    pub known: f64,
    pub unpriced: usize,
}

#[derive(Debug, Serialize)]
pub struct OrderView {
    #[serde(flatten)]
    pub order: Order,
    pub number: i64,
    pub status: Status,
    pub started_on: Option<String>,
    pub done_on: Option<String>,
    pub my_note: String,
    pub ticked: Vec<bool>,
    pub waits: Vec<Wait>,
    /// No longer in the plan, but started.
    pub dropped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Ready,
    Started,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Wait {
    Order { order: String },
    Part { item: String, short: f64, coming: f64 },
    Hold { text: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct Purchase {
    pub id: i64,
    pub item: String,
    pub qty: f64,
    pub paid: Option<f64>,
    pub supplier: String,
    pub ordered_on: String,
    pub arrived_on: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Start {
        order: String,
    },
    Finish {
        order: String,
    },
    /// Back to not started. Its parts are free again.
    Reopen {
        order: String,
    },
    Step {
        order: String,
        step: String,
        done: bool,
    },
    Note {
        order: String,
        text: String,
    },
    /// No price means unknown.
    Price {
        item: String,
        price: Option<f64>,
        supplier: String,
        url: String,
    },
    Buy {
        item: String,
        packs: f64,
        paid: Option<f64>,
        supplier: String,
        date: String,
        arrived: bool,
    },
    Arrive {
        id: i64,
        date: String,
    },
    /// Takes a purchase entered by mistake off the list.
    Unbuy {
        id: i64,
    },
}

fn sql(e: rusqlite::Error) -> String {
    format!("Database: {e}")
}

fn json<T: serde::de::DeserializeOwned>(text: &str) -> Res<T> {
    serde_json::from_str(text).map_err(|e| format!("Database: {e}"))
}

/// Copies a database to a new file. The old one stays as it is.
pub fn copy(from: &Path, to: &Path) -> Res<()> {
    let db = Connection::open(from).map_err(sql)?;
    db.execute("VACUUM INTO ?1", [to.to_string_lossy()]).map_err(sql)?;
    Ok(())
}

impl Store {
    pub fn open(file: &Path) -> Res<Self> {
        Self::with(Connection::open(file).map_err(sql)?)
    }

    pub fn in_memory() -> Res<Self> {
        Self::with(Connection::open_in_memory().map_err(sql)?)
    }

    fn with(mut db: Connection) -> Res<Self> {
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(sql)?;
        let version = version as usize;
        if version > MIGRATIONS.len() {
            return Err("This database was made by a newer version of JobView.".into());
        }
        for (n, step) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = db.transaction().map_err(sql)?;
            tx.execute_batch(step).map_err(sql)?;
            tx.pragma_update(None, "user_version", n as i64 + 1).map_err(sql)?;
            tx.commit().map_err(sql)?;
        }
        Ok(Self { db })
    }

    /// Takes on a plan, if it isn't the one already here. Purchases, prices, notes and progress stay.
    /// An order that has been started keeps the parts and steps it had then.
    pub fn load(&mut self, plan: &Snapshot) -> Res<bool> {
        let text = serde_json::to_string(plan).map_err(|e| e.to_string())?;
        let tx = self.db.transaction().map_err(sql)?;
        let before: Option<String> = tx.query_row("SELECT text FROM plan", [], |r| r.get(0)).optional().map_err(sql)?;
        if before.as_ref() == Some(&text) {
            return Ok(false);
        }
        load(&tx, plan, &text).map_err(sql)?;
        tx.commit().map_err(sql)?;
        Ok(true)
    }

    pub fn state(&self) -> Res<State> {
        state(&self.db)
    }

    pub fn change(&mut self, change: Change) -> Res<State> {
        let tx = self.db.transaction().map_err(sql)?;
        let before = state(&tx)?;
        apply(&tx, &before, change)?;
        let after = state(&tx)?;
        // Nothing may be used that isn't there, whichever way the change went about it.
        let free: HashMap<_, _> = before.items.iter().map(|i| (&i.item.key, i.free)).collect();
        if let Some(i) = after.items.iter().find(|i| i.free < -NEAR && i.free < free.get(&i.item.key).copied().unwrap_or(0.0) - NEAR) {
            return Err(format!("Can't undo that: {} is already used in another order.", i.item.name));
        }
        tx.commit().map_err(sql)?;
        Ok(after)
    }
}

fn load(tx: &Transaction, plan: &Snapshot, text: &str) -> rusqlite::Result<()> {
    tx.execute("INSERT INTO plan VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET text = ?1", [text])?;
    // Parts that were bought stay, even if the plan no longer has them.
    tx.execute("DELETE FROM item WHERE key NOT IN (SELECT item FROM purchase)", [])?;
    tx.execute("UPDATE item SET seq = -1", [])?;
    for (n, i) in plan.items.iter().enumerate() {
        tx.execute("INSERT INTO item VALUES (?1, ?2, ?3) ON CONFLICT (key) DO UPDATE SET seq = ?2, data = ?3", params![i.key, n as i64, encode(i)])?;
    }
    tx.execute("DELETE FROM line", [])?;
    for l in &plan.lines {
        tx.execute("INSERT INTO line VALUES (?1, ?2, ?3)", params![l.parent, l.child, l.qty])?;
    }
    tx.execute("DELETE FROM works_order WHERE key NOT IN (SELECT key FROM order_state WHERE status != 'open')", [])?;
    tx.execute("UPDATE works_order SET current = 0", [])?;
    for (n, o) in plan.orders.iter().enumerate() {
        tx.execute("INSERT INTO works_order VALUES (?1, ?2, 1, ?3) ON CONFLICT (key) DO UPDATE SET seq = ?2, current = 1", params![o.key, n as i64, encode(o)])?;
        tx.execute("INSERT INTO order_number (key) SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM order_number WHERE key = ?1)", [&o.key])?;
    }
    Ok(())
}

fn encode<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("plain data")
}

fn rows<T>(db: &Connection, query: &str, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Res<Vec<T>> {
    let mut statement = db.prepare(query).map_err(sql)?;
    statement.query_map([], f).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)
}

fn state(db: &Connection) -> Res<State> {
    let text: String = db.query_row("SELECT text FROM plan", [], |r| r.get(0)).map_err(sql)?;
    let plan: Snapshot = json(&text)?;
    let purchases = rows(db, "SELECT id, item, qty, paid, supplier, ordered_on, arrived_on FROM purchase ORDER BY ordered_on, id", |r| {
        Ok(Purchase { id: r.get(0)?, item: r.get(1)?, qty: r.get(2)?, paid: r.get(3)?, supplier: r.get(4)?, ordered_on: r.get(5)?, arrived_on: r.get(6)? })
    })?;
    let prices: HashMap<String, (Option<f64>, String, String, String)> =
        rows(db, "SELECT item, price, supplier, url, set_on FROM price", |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))))?.into_iter().collect();
    let ticks: HashSet<(String, String)> = rows(db, "SELECT key, step FROM step_done", |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let raw = rows(
        db,
        "SELECT o.data, o.current, n.number, coalesce(s.status, 'open'), s.started_on, s.done_on, coalesce(s.note, '')
         FROM works_order o JOIN order_number n USING (key) LEFT JOIN order_state s USING (key) ORDER BY o.current DESC, o.seq",
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
    )?;
    let mut orders = Vec::new();
    for (data, current, number, status, started_on, done_on, my_note) in raw {
        let order: Order = json(&data)?;
        let ticked = order.steps.iter().map(|s| ticks.contains(&(order.key.clone(), s.clone()))).collect();
        let status = match status.as_str() {
            "done" => Status::Done,
            "started" => Status::Started,
            _ => Status::Waiting,
        };
        orders.push(OrderView { order, number, status, started_on, done_on, my_note, ticked, waits: vec![], dropped: !current });
    }

    let (mut used_up, mut most, mut taken, mut arrived, mut bought) = (HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new());
    let add = |m: &mut HashMap<String, f64>, k: &str, q: f64| *m.entry(k.to_string()).or_default() += q;
    for o in &orders {
        for (k, q) in &o.order.parts {
            add(&mut used_up, k, *q);
            if matches!(o.status, Status::Started | Status::Done) {
                add(&mut taken, k, *q);
            }
        }
        for (k, q) in &o.order.needs {
            let m: &mut f64 = most.entry(k.clone()).or_default();
            *m = m.max(*q);
        }
        if let (Some(i), Status::Done) = (&o.order.item, o.status) {
            add(&mut arrived, i, o.order.qty);
        }
    }
    for p in &purchases {
        add(&mut bought, &p.item, p.qty);
        if p.arrived_on.is_some() {
            add(&mut arrived, &p.item, p.qty);
        }
    }
    let of = |m: &HashMap<String, f64>, k: &str| m.get(k).copied().unwrap_or(0.0);

    let done: HashSet<String> = orders.iter().filter(|o| o.status == Status::Done).map(|o| o.order.key.clone()).collect();
    let mut items = Vec::new();
    for (data, seq) in rows(db, "SELECT data, seq FROM item ORDER BY seq < 0, seq", |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let mut item: Item = json(&data)?;
        if let Some((price, supplier, url, set_on)) = prices.get(&item.key) {
            (item.price, item.supplier, item.url, item.price_date) = (*price, supplier.clone(), url.clone(), set_on.clone());
        }
        let k = item.key.as_str();
        let needed = of(&used_up, k).max(of(&most, k));
        let short = needed - of(&bought, k);
        items.push(ItemView {
            needed,
            bought: of(&bought, k),
            arrived: of(&arrived, k),
            free: of(&arrived, k) - of(&taken, k),
            packs_to_buy: if item.made || short <= NEAR { 0.0 } else { (short / item.pack - NEAR).ceil() },
            released: item.gate.as_ref().is_none_or(|g| done.contains(g)),
            cost: Cost::default(),
            dropped: seq < 0,
            item,
        });
    }
    let costs = costs(&items, &plan.lines);
    for i in &mut items {
        i.cost = costs[&i.item.key];
    }

    let by_key: HashMap<&str, &ItemView> = items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    for o in orders.iter_mut().filter(|o| o.status == Status::Waiting) {
        let hold = (!o.order.hold.is_empty()).then(|| Wait::Hold { text: o.order.hold.clone() });
        let after = o.order.after.iter().filter(|a| !done.contains(*a)).map(|a| Wait::Order { order: a.clone() });
        let short = |k: &String, q: f64, have: f64| {
            (have < q - NEAR).then(|| Wait::Part { item: k.clone(), short: q - have, coming: of(&bought, k) - if by_key[k.as_str()].item.made { 0.0 } else { of(&arrived, k) } })
        };
        // What isn't used up only has to have arrived once.
        let parts = o.order.parts.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.free));
        let needs = o.order.needs.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.arrived));
        o.waits = hold.into_iter().chain(after).chain(parts).chain(needs).collect();
        if o.waits.is_empty() {
            o.status = Status::Ready;
        }
    }

    let mut money =
        Money { spent: purchases.iter().filter_map(|p| p.paid).fold(0.0, |a, b| a + b), paid_unknown: purchases.iter().filter(|p| p.paid.is_none()).count(), ..Default::default() };
    for i in items.iter().filter(|i| i.packs_to_buy > 0.0) {
        match i.item.price {
            Some(p) => money.to_spend += p * i.packs_to_buy,
            None => money.unpriced += 1,
        }
    }
    Ok(State { name: plan.name, root: plan.root, tracker: plan.tracker, commit: plan.commit, stages: plan.stages, items, lines: plan.lines, orders, purchases, money })
}

fn costs(items: &[ItemView], lines: &[Line]) -> HashMap<String, Cost> {
    let mut parts: HashMap<&str, Vec<&Line>> = HashMap::new();
    for l in lines {
        parts.entry(&l.parent).or_default().push(l);
    }
    let by_key: HashMap<&str, &Item> = items.iter().map(|i| (i.item.key.as_str(), &i.item)).collect();
    fn cost<'a>(key: &'a str, by_key: &HashMap<&str, &Item>, parts: &HashMap<&'a str, Vec<&'a Line>>) -> (f64, HashSet<&'a str>) {
        match by_key.get(key) {
            Some(i) if !i.made => match i.price {
                Some(p) => (p / i.pack, HashSet::new()),
                None => (0.0, HashSet::from([key])),
            },
            _ => parts.get(key).into_iter().flatten().fold((0.0, HashSet::new()), |(sum, mut unknown), l| {
                let (each, more) = cost(&l.child, by_key, parts);
                unknown.extend(more);
                (sum + each * l.qty, unknown)
            }),
        }
    }
    items
        .iter()
        .map(|i| {
            let (known, unknown) = cost(&i.item.key, &by_key, &parts);
            (i.item.key.clone(), Cost { known, unpriced: unknown.len() })
        })
        .collect()
}

fn apply(tx: &Transaction, now: &State, change: Change) -> Res<()> {
    let order = |key: &str| now.orders.iter().find(|o| o.order.key == key).ok_or("There is no such works order.");
    let item = |key: &str| now.items.iter().find(|i| i.item.key == key && !i.item.made).ok_or("There is no such bought part.");
    let amount = |v: Option<f64>| if v.is_none_or(|v| v.is_finite() && v >= 0.0) { Ok(v) } else { Err("That isn't an amount of money.") };
    let run = |text: &str, values: &[&dyn rusqlite::ToSql]| tx.execute(text, values).map_err(sql);
    match change {
        Change::Start { order: key } => {
            if order(&key)?.status != Status::Ready {
                return Err("It isn't ready to start.".into());
            }
            run(
                "INSERT INTO order_state (key, status, started_on) VALUES (?1, 'started', date('now', 'localtime'))
                 ON CONFLICT (key) DO UPDATE SET status = 'started', started_on = date('now', 'localtime'), done_on = NULL",
                &[&key],
            )?;
        }
        Change::Finish { order: key } => {
            let o = order(&key)?;
            if o.status != Status::Started {
                return Err("It hasn't been started.".into());
            }
            if o.ticked.contains(&false) {
                return Err("Tick every step first.".into());
            }
            run("UPDATE order_state SET status = 'done', done_on = date('now', 'localtime') WHERE key = ?1", &[&key])?;
        }
        Change::Reopen { order: key } => {
            let o = order(&key)?;
            if !matches!(o.status, Status::Started | Status::Done) {
                return Err("It hasn't been started.".into());
            }
            if let Some(later) = now.orders.iter().find(|l| matches!(l.status, Status::Started | Status::Done) && l.order.after.contains(&key)) {
                return Err(format!("Can't undo that: WO-{:03} came after it and has been started.", later.number));
            }
            run("UPDATE order_state SET status = 'open', started_on = NULL, done_on = NULL WHERE key = ?1", &[&key])?;
        }
        Change::Step { order: key, step, done } => {
            let o = order(&key)?;
            if o.status != Status::Started {
                return Err("Start the order first.".into());
            }
            if !o.order.steps.contains(&step) {
                return Err("There is no such step.".into());
            }
            let text = if done { "INSERT OR IGNORE INTO step_done VALUES (?1, ?2)" } else { "DELETE FROM step_done WHERE key = ?1 AND step = ?2" };
            run(text, &[&key, &step])?;
        }
        Change::Note { order: key, text } => {
            order(&key)?;
            run("INSERT INTO order_state (key, status, note) VALUES (?1, 'open', ?2) ON CONFLICT (key) DO UPDATE SET note = ?2", &[&key, &text])?;
        }
        Change::Price { item: key, price, supplier, url } => {
            item(&key)?;
            if !url.is_empty() && !url.starts_with("https://") {
                return Err("The link must start with https://".into());
            }
            run(
                "INSERT INTO price VALUES (?1, ?2, ?3, ?4, date('now', 'localtime')) ON CONFLICT (item) DO UPDATE SET price = ?2, supplier = ?3, url = ?4, set_on = excluded.set_on",
                &[&key, &amount(price)?, &supplier, &url],
            )?;
        }
        Change::Buy { item: key, packs, paid, supplier, date, arrived } => {
            let i = item(&key)?;
            if !(packs.is_finite() && packs > 0.0) {
                return Err("How many did you buy?".into());
            }
            let date = day(tx, &date)?;
            run(
                "INSERT INTO purchase (item, qty, paid, supplier, ordered_on, arrived_on) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                &[&key, &(packs * i.item.pack), &amount(paid)?, &supplier, &date, &arrived.then_some(&date)],
            )?;
        }
        Change::Arrive { id, date } => {
            let date = day(tx, &date)?;
            if run("UPDATE purchase SET arrived_on = ?2 WHERE id = ?1 AND arrived_on IS NULL", &[&id, &date])? != 1 {
                return Err("That purchase isn't on its way.".into());
            }
        }
        Change::Unbuy { id } => {
            if run("DELETE FROM purchase WHERE id = ?1", &[&id])? != 1 {
                return Err("There is no such purchase.".into());
            }
        }
    }
    Ok(())
}

fn day(tx: &Transaction, text: &str) -> Res<String> {
    let same: Option<String> = tx.query_row("SELECT date(?1)", [text], |r| r.get(0)).map_err(sql)?;
    same.filter(|d| d == text).ok_or_else(|| "That isn't a date.".into())
}

// ------------------------------------------------------------------ spreadsheets

pub fn export(state: &State, what: &str) -> Res<String> {
    let mut out = csv::Writer::from_writer(vec![]);
    let bad = |e: csv::Error| e.to_string();
    let money = |v: f64| format!("{v:.2}");
    let number = |key: &str| state.orders.iter().find(|o| o.order.key == key).map(|o| format!("WO-{:03}", o.number)).unwrap_or_default();
    let names: HashMap<&str, &ItemView> = state.items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    let link = |issue: Option<u32>| issue.map(|n| format!("#{n}")).unwrap_or_default();
    match what {
        "buying" => {
            out.write_record([
                "Part",
                "Part number",
                "Category",
                "Needed",
                "Unit",
                "Bought",
                "Arrived",
                "Packs to buy",
                "Pack size",
                "Price a pack",
                "Cost",
                "Supplier",
                "Link",
                "Price date",
                "Wait for",
                "Issue",
                "Note",
            ])
            .map_err(bad)?;
            for v in state.items.iter().filter(|v| !v.item.made) {
                let i = &v.item;
                let price = i.price.map(|p| if p < 1.0 { format!("{p:.4}") } else { money(p) }).unwrap_or_default();
                out.write_record([
                    &i.name,
                    &i.mpn,
                    &i.category,
                    &v.needed.to_string(),
                    &i.unit,
                    &v.bought.to_string(),
                    &v.arrived.to_string(),
                    &v.packs_to_buy.to_string(),
                    &i.pack.to_string(),
                    &price,
                    &i.price.map(|p| money(p * v.packs_to_buy)).unwrap_or_default(),
                    &i.supplier,
                    &i.url,
                    &i.price_date,
                    &i.gate.as_deref().filter(|_| !v.released).map(number).unwrap_or_default(),
                    &link(i.issue),
                    &i.note,
                ])
                .map_err(bad)?;
            }
        }
        "bom" => {
            out.write_record(["Level", "Part", "Part number", "Quantity", "In all", "Unit", "Known cost of one", "Parts without a price"]).map_err(bad)?;
            let mut stack: Vec<(usize, &str, f64, f64)> = state.items.iter().rev().filter(|i| i.item.trial).map(|i| (0, i.item.key.as_str(), 1.0, 1.0)).collect();
            stack.push((0, &state.root, 1.0, 1.0));
            while let Some((level, key, qty, all)) = stack.pop() {
                let v = names[key];
                out.write_record([
                    level.to_string(),
                    v.item.name.clone(),
                    v.item.mpn.clone(),
                    qty.to_string(),
                    all.to_string(),
                    v.item.unit.clone(),
                    format!("{:.4}", v.cost.known),
                    v.cost.unpriced.to_string(),
                ])
                .map_err(bad)?;
                stack.extend(state.lines.iter().rev().filter(|l| l.parent == key).map(|l| (level + 1, l.child.as_str(), l.qty, all * l.qty)));
            }
        }
        "orders" => {
            out.write_record(["Number", "Works order", "Stage", "Quantity", "Status", "Waiting for", "Started", "Finished", "File", "Issue", "Steps", "Note"]).map_err(bad)?;
            for o in &state.orders {
                let waits: Vec<_> = o
                    .waits
                    .iter()
                    .map(|w| match w {
                        Wait::Order { order } => number(order),
                        Wait::Hold { text } => text.clone(),
                        Wait::Part { item, short, .. } => format!("{short} × {}", names[item.as_str()].item.name),
                    })
                    .collect();
                let steps: Vec<_> = o.order.steps.iter().enumerate().map(|(n, s)| format!("{}. {s}", n + 1)).collect();
                out.write_record([
                    format!("WO-{:03}", o.number),
                    o.order.name.clone(),
                    o.order.stage.clone(),
                    o.order.qty.to_string(),
                    format!("{:?}", o.status),
                    waits.join("; "),
                    o.started_on.clone().unwrap_or_default(),
                    o.done_on.clone().unwrap_or_default(),
                    o.order.source.clone(),
                    link(o.order.issue),
                    steps.join("\n"),
                    o.my_note.clone(),
                ])
                .map_err(bad)?;
            }
        }
        _ => return Err(format!("There is no list `{what}`.")),
    }
    String::from_utf8(out.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

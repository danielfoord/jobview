//! The database: the parts list, what has been bought, made and ticked off, and the history of all that.
//!
//! The tables `item`, `line` and `works_order` are the one parts list. Everything reads it from there. The plan built
//! into the app fills a new database, and after that it is only an offer: [`Store::load`] never replaces anything.

use crate::plan::{Item, Line, Order, Snapshot};
use indexmap::IndexMap;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

mod edit;
use edit::Files;
pub use edit::{Edit, find_order, find_part};
mod sources;
pub use sources::{POUNDS, Quote, Search, Source, Sourcing, quoted};

type Res<T> = Result<T, String>;
const NEAR: f64 = 1e-6;

/// Each entry takes the database from one version to the next. Never change one that has been used.
const MIGRATIONS: &[&str] = &[
    "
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
",
    "
    CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    -- Model files the user added. The copies are in a folder next to the database, named by id.
    CREATE TABLE model (id INTEGER PRIMARY KEY AUTOINCREMENT, item TEXT NOT NULL, name TEXT NOT NULL, extension TEXT NOT NULL, added_on TEXT NOT NULL);
",
    "
    -- The text of the plan was a second parts list. The list is in the tables, which stay as they are.
    CREATE TABLE project (id INTEGER PRIMARY KEY CHECK (id = 1), data TEXT NOT NULL);
    INSERT INTO project SELECT 1, json_object('name', coalesce(json_extract(text, '$.name'), ''), 'root', coalesce(json_extract(text, '$.root'), ''),
        'tracker', coalesce(json_extract(text, '$.tracker'), ''), 'commit', coalesce(json_extract(text, '$.commit'), ''),
        'stages', json(coalesce(json_extract(text, '$.stages'), '[]'))) FROM plan;
    -- The built-in plan last taken on, row by row as it would be in `tbl`. Only to tell what a newer one changes, and what the user did.
    CREATE TABLE base (tbl TEXT NOT NULL, key TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY (tbl, key));
    INSERT INTO base SELECT 'item', json_extract(j.value, '$.key'), json_object('key', json_extract(j.value, '$.key'), 'seq', j.key, 'data', j.value || '')
        FROM plan, json_each(plan.text, '$.items') j;
    INSERT INTO base SELECT 'line', json_extract(j.value, '$.parent') || char(10) || json_extract(j.value, '$.child'), j.value || ''
        FROM plan, json_each(plan.text, '$.lines') j;
    INSERT INTO base SELECT 'works_order', json_extract(j.value, '$.key'), json_object('key', json_extract(j.value, '$.key'), 'seq', j.key, 'current', 1, 'data', j.value || '')
        FROM plan, json_each(plan.text, '$.orders') j;
    INSERT INTO base SELECT 'project', '1', json_object('id', 1, 'data', data) FROM project;
    DROP TABLE plan;
    -- An order without a number was never shown.
    INSERT INTO order_number (key) SELECT key FROM works_order WHERE key NOT IN (SELECT key FROM order_number) ORDER BY seq;
    -- What changed, when and by what. Each row before and after, as JSON; nothing if it wasn't there.
    CREATE TABLE history (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL, by TEXT NOT NULL, what TEXT NOT NULL);
    CREATE TABLE history_row (entry INTEGER NOT NULL, tbl TEXT NOT NULL, key TEXT NOT NULL, before TEXT, after TEXT, PRIMARY KEY (entry, tbl, key));
",
    sources::MIGRATION,
];

struct Table {
    name: &'static str,
    key: &'static [&'static str],
}

/// The parts list, and which plan it came from. A newer built-in plan changes these, and going back in the history undoes it.
const LIST: &[Table] = &[
    Table { name: "item", key: &["key"] },
    Table { name: "line", key: &["parent", "child"] },
    Table { name: "works_order", key: &["key"] },
    Table { name: "project", key: &["id"] },
    Table { name: "base", key: &["tbl", "key"] },
];

/// What was done with it. The history tells of this too, but going back leaves it alone.
const DONE: &[Table] = &[
    Table { name: "order_state", key: &["key"] },
    Table { name: "step_done", key: &["key", "step"] },
    Table { name: "source", key: &["id"] },
    Table { name: "sourced", key: &["item"] },
    Table { name: "searched", key: &["item"] },
    Table { name: "purchase", key: &["id"] },
    Table { name: "model", key: &["id"] },
];

/// A table and the key in it, whose parts are on lines of their own.
type Key = (&'static str, String);
/// Rows as JSON, in the order of the tables.
type Rows = IndexMap<Key, String>;

/// Who makes a change, for the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    App,
    /// Claude Code, or another MCP client.
    Mcp,
    /// A newer built-in plan.
    Update,
    /// Going back to an earlier version.
    Restore,
}

/// What the database knows of the project itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Facts {
    name: String,
    root: String,
    tracker: String,
    commit: String,
    stages: Vec<String>,
}

pub struct Store {
    db: Connection,
    /// Where the user's model files are kept. None if nothing is kept.
    models: Option<PathBuf>,
    /// Who uses this one.
    pub by: By,
    built_in: Option<Snapshot>,
}

#[derive(Debug, Serialize)]
pub struct State {
    pub name: String,
    pub root: String,
    pub tracker: String,
    pub commit: String,
    /// Where the project's files are on this computer, once the user has said so.
    pub folder: Option<String>,
    pub stages: Vec<String>,
    pub items: Vec<ItemView>,
    pub lines: Vec<Line>,
    pub orders: Vec<OrderView>,
    pub purchases: Vec<Purchase>,
    pub money: Money,
    /// Parts still to buy without a shop or a link.
    pub no_source: usize,
    /// What is wrong with the list. Everything else still works.
    pub problems: Vec<Problem>,
    /// A built-in plan that differs from the one last taken on.
    pub offer: Option<Offer>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    pub text: String,
    /// What to do about it.
    pub todo: String,
    /// The part or works order to look at, if it is there.
    pub item: Option<String>,
    pub order: Option<String>,
    /// Too few of something are made. Another change can still settle that, so it doesn't stop one.
    #[serde(skip)]
    pub short: bool,
}

/// What a change did, or would do.
#[derive(Debug, Serialize)]
pub struct Done {
    pub state: State,
    /// Each part of it in plain words.
    pub says: Vec<String>,
    /// What it brings that is worth a second look.
    pub doubts: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Offer {
    pub commit: String,
    /// The user chose to keep their own list, so there is no need to ask.
    pub refused: bool,
    pub differs: Vec<Differs>,
}

/// One row of the list, before and after.
#[derive(Debug, PartialEq, Serialize)]
pub struct Differs {
    /// A part, a works order, or what goes into what.
    pub kind: &'static str,
    pub name: String,
    pub how: How,
    /// What is other about it.
    pub detail: String,
    /// The user changed it too, so it stays as it is.
    pub kept: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    Added,
    Changed,
    Removed,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: i64,
    pub at: String,
    pub by: String,
    pub what: String,
    /// What it changed in the list. Without any there is nothing to go back from.
    pub differs: Vec<Differs>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Money {
    pub spent: f64,
    /// Purchases recorded without what they cost.
    pub paid_unknown: usize,
    pub to_spend: f64,
    /// Parts still to buy that have no price.
    pub unpriced: usize,
    /// Parts still to buy with a price in another currency. That isn't in `to_spend`, and is never converted.
    pub foreign: usize,
    /// Orders without a finished design, so more may have to be bought.
    pub undesigned: usize,
    /// False if anything is missing from `spent` or `to_spend`: then it is only the least it can be.
    pub spent_complete: bool,
    pub to_spend_complete: bool,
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
    /// No longer in the plan, but bought or given a model.
    pub dropped: bool,
    /// The user's own first.
    pub models: Vec<ModelView>,
    /// Where it can be bought. The first is the one it is bought from, and what `item` says about shop, link and price.
    pub sources: Vec<Source>,
    /// None for what is made.
    pub sourcing: Option<Sourcing>,
    /// When the user looked for it and found nothing.
    pub searched: Option<Search>,
    /// Still to be bought, and there is no shop and no link.
    pub no_source: bool,
}

impl ItemView {
    /// Its price is in another currency.
    pub fn is_foreign(&self) -> bool {
        self.item.price.is_none() && self.sources.first().is_some_and(|s| s.price.is_some())
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelView {
    /// Of a file the user added.
    pub id: Option<i64>,
    /// The file's name, or its path in the project.
    pub name: String,
    pub parts: Vec<String>,
    /// None if it isn't there.
    pub path: Option<String>,
    /// Other when the file has changed.
    pub version: String,
}

/// Of one. Bought parts count as the share of a pack that is used.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Cost {
    /// In pounds.
    pub known: f64,
    pub unpriced: usize,
    /// Priced in another currency, so not in `known`.
    pub foreign: usize,
    /// Things in it without a finished design. What they take isn't known yet.
    pub undesigned: usize,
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
    /// Which of its parts are still to be bought and have no source. Nothing once it is started.
    pub no_source: Vec<String>,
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
    Order {
        order: String,
    },
    Part {
        item: String,
        short: f64,
        coming: f64,
    },
    Hold {
        text: String,
    },
    /// A part or an order that isn't in the list.
    Missing {
        key: String,
    },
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
    /// Of the source it is bought from, in pounds. No price means unknown.
    Price {
        item: String,
        price: Option<f64>,
        supplier: String,
        url: String,
    },
    /// Changes one of a part's sources, or adds one if there is no id.
    Source {
        item: String,
        id: Option<i64>,
        quote: Quote,
        /// Puts it before the others.
        #[serde(default)]
        first: bool,
    },
    RemoveSource {
        item: String,
        id: i64,
    },
    /// Buys it from this one: puts it before its other sources.
    PreferSource {
        item: String,
        id: i64,
    },
    /// The user looked for it and found nothing. No note takes that back.
    Searched {
        item: String,
        note: Option<String>,
    },
    /// All of them, or none if one is refused.
    Buy {
        lines: Vec<Bought>,
        date: String,
        arrived: bool,
    },
    Arrive {
        ids: Vec<i64>,
        date: String,
    },
    /// Takes a purchase entered by mistake off the list.
    Unbuy {
        id: i64,
    },
    /// Where the project's files are.
    Folder {
        path: String,
    },
    /// Keeps a copy of a model file.
    AddModel {
        item: String,
        path: String,
    },
    RemoveModel {
        id: i64,
    },
    /// Changes the list itself. All of them, or none if one is refused.
    Edit {
        edits: Vec<Edit>,
    },
    /// The answer to the offer: takes on the built-in plan, or keeps the list as it is.
    Plan {
        take: bool,
    },
    /// Takes the list back to how it was before this entry of the history. Purchases, prices, progress and notes stay.
    Restore {
        before: i64,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bought {
    pub item: String,
    pub packs: f64,
    /// For all the packs together. None means unknown.
    pub paid: Option<f64>,
    pub supplier: String,
}

pub(crate) fn sql(e: rusqlite::Error) -> String {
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

/// A setting, by its name.
pub(crate) fn get(db: &Connection, key: &str) -> Res<Option<String>> {
    db.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional().map_err(sql)
}

pub(crate) fn set(db: &Connection, key: &str, value: Option<&str>) -> Res<()> {
    match value {
        Some(value) => db.execute("INSERT INTO setting VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2", [key, value]),
        None => db.execute("DELETE FROM setting WHERE key = ?1", [key]),
    }
    .map_err(sql)?;
    Ok(())
}

impl Store {
    pub fn open(file: &Path) -> Res<Self> {
        Self::with(Connection::open(file).map_err(sql)?, Some(file.with_extension("models")))
    }

    pub fn in_memory() -> Res<Self> {
        Self::with(Connection::open_in_memory().map_err(sql)?, None)
    }

    fn with(mut db: Connection, models: Option<PathBuf>) -> Res<Self> {
        Self::migrate(&mut db)?;
        Ok(Self { db, models, by: By::App, built_in: None })
    }

    pub(crate) fn db(&self) -> &Connection {
        &self.db
    }

    /// Takes on everything in another database file. Programs that have this one open go on with the new content.
    pub(crate) fn replace(&mut self, file: &Path) -> Res<()> {
        // On the file, so that one from a newer JobView is refused before anything is lost.
        Self::migrate(&mut Connection::open(file).map_err(sql)?)?;
        self.db.restore("main", file, rusqlite::backup::NO_PROGRESS).map_err(sql)
    }

    fn migrate(db: &mut Connection) -> Res<()> {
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
        Ok(())
    }

    /// Fills a new database with the plan built into the app. A list that is there already is never touched: if the
    /// plan is another one than was last taken on, `state` has an offer, and `Change::Plan` is the answer.
    pub fn load(&mut self, plan: &Snapshot) -> Res<bool> {
        // Through text and back, as what it is compared with has been.
        self.built_in = Some(json(&encode(plan))?);
        let tx = self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(sql)?;
        if !is_new(&tx)? {
            return Ok(false);
        }
        for (key, row) in &rows_of(plan) {
            put(&tx, key, Some(row))?;
            put(&tx, &base_key(key), Some(&base_row(key, row)))?;
        }
        tx.commit().map_err(sql)?;
        Ok(true)
    }

    /// Whether a plan was ever taken on.
    pub fn is_new(&self) -> Res<bool> {
        is_new(&self.db)
    }

    /// Other once another program, such as `jobview mcp`, has changed the database.
    pub fn version(&self) -> Res<i64> {
        self.db.pragma_query_value(None, "data_version", |r| r.get(0)).map_err(sql)
    }

    pub fn today(&self) -> Res<String> {
        self.db.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0)).map_err(sql)
    }

    pub fn state(&self) -> Res<State> {
        state(&self.db, self.models.as_deref(), self.built_in.as_ref())
    }

    /// The project's folder, and the commit that the list was made from. For `repo::view`.
    pub fn connection(&self) -> Res<(Option<String>, String)> {
        let folder = self.db.query_row("SELECT value FROM setting WHERE key = 'folder'", [], |r| r.get(0)).optional().map_err(sql)?;
        let commit: Option<String> = self.db.query_row("SELECT json_extract(data, '$.commit') FROM project", [], |r| r.get(0)).optional().map_err(sql)?.flatten();
        Ok((folder, commit.unwrap_or_default()))
    }

    /// Every change, the newest first.
    pub fn history(&self) -> Res<Vec<Entry>> {
        history(&self.db)
    }

    /// The file of an item's model, by its place in the list.
    pub fn model(&self, item: &str, n: usize) -> Res<ModelView> {
        let state = self.state()?;
        let found = state.items.into_iter().find(|i| i.item.key == item).and_then(|i| i.models.into_iter().nth(n));
        found.filter(|m| m.path.is_some()).ok_or_else(|| "That model file isn't there.".into())
    }

    /// The one way to write. All of it or nothing, with an entry in the history.
    pub fn change(&mut self, change: Change) -> Res<State> {
        self.make(change, false).map(|done| done.state)
    }

    /// As `change`, but tells what it did too. A preview is the same up to the end, and then leaves everything as it was.
    pub fn make(&mut self, change: Change, preview: bool) -> Res<Done> {
        let by = match change {
            Change::Plan { .. } => By::Update,
            Change::Restore { .. } => By::Restore,
            _ => self.by,
        };
        match change {
            _ if preview => {}
            Change::Plan { take: true } => self.put_aside("before-plan")?,
            Change::Restore { .. } => self.put_aside("before-going-back")?,
            _ => {}
        }
        // Holds off the other program from the first look, not only from the first write.
        let tx = self.db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(sql)?;
        let (dir, plan) = (self.models.as_deref(), self.built_in.as_ref());
        let before = state(&tx, dir, plan)?;
        let rows = all_rows(&tx)?;
        let mut files = Files::new(dir);
        let edited = matches!(change, Change::Edit { .. });
        let says = match change {
            Change::Edit { edits } => edit::apply_all(&tx, &before, edits, &mut files)?,
            change => {
                let what = sentence(&tx, &before, &change)?;
                apply(&tx, &before, change, &mut files, plan)?;
                what.into_iter().collect()
            }
        };
        if !says.is_empty() {
            note(&tx, by, &says.join("; "), &rows)?;
        }
        // Before the look at the result, which says whether they are there. Gone again if it is refused.
        let copies = if preview { None } else { Some(files.copy()?) };
        let after = state(&tx, dir, plan)?;
        // Nothing may be used that isn't there, whichever way the change went about it.
        let free: HashMap<_, _> = before.items.iter().map(|i| (&i.item.key, i.free)).collect();
        if let Some(i) = after.items.iter().find(|i| i.free < -NEAR && i.free < free.get(&i.item.key).copied().unwrap_or(0.0) - NEAR) {
            return Err(format!("Can't undo that: {} is already used in another order.", i.item.name));
        }
        let doubts = if edited { edit::judge(&before, &after)? } else { vec![] };
        if let Some(copies) = copies {
            tx.commit().map_err(sql)?;
            files.done(copies);
        }
        Ok(Done { state: after, says, doubts })
    }

    /// A copy of the database, before much of it changes at once. One in memory has nowhere to put it.
    fn put_aside(&self, name: &str) -> Res<()> {
        let Some(file) = self.db.path().filter(|p| !p.is_empty()).map(PathBuf::from) else { return Ok(()) };
        let at: String = self.db.query_row("SELECT strftime('%Y-%m-%d-%H%M%f', 'now', 'localtime')", [], |r| r.get(0)).map_err(sql)?;
        copy(&file, &crate::backup::aside(&file, &format!("{name}-{}", at.replace('.', "")))?)
    }
}

fn is_new(db: &Connection) -> Res<bool> {
    db.query_row("SELECT NOT EXISTS (SELECT 1 FROM project)", [], |r| r.get(0)).map_err(sql)
}

// ------------------------------------------------------------------ rows

impl Table {
    /// Its key as one text, in SQL.
    fn key(&self) -> String {
        self.key.iter().map(|k| format!("CAST(\"{k}\" AS TEXT)")).collect::<Vec<_>>().join(" || char(10) || ")
    }
}

fn table(name: &str) -> &'static Table {
    LIST.iter().chain(DONE).find(|t| t.name == name).expect("a table of the lists above")
}

fn read_rows<'a>(db: &Connection, tables: impl Iterator<Item = &'a Table>) -> Res<Rows> {
    use rusqlite::types::ValueRef;
    let mut all = Rows::new();
    for t in tables {
        let mut statement = db.prepare(&format!("SELECT {}, * FROM {} ORDER BY rowid", t.key(), t.name)).map_err(sql)?;
        let columns: Vec<String> = statement.column_names().skip(1).map(|c| c.to_string()).collect();
        let mut rows = statement.query([]).map_err(sql)?;
        while let Some(r) = rows.next().map_err(sql)? {
            let mut row = serde_json::Map::new();
            for (n, column) in columns.iter().enumerate() {
                let value = match r.get_ref(n + 1).map_err(sql)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(v) => v.into(),
                    ValueRef::Real(v) => v.into(),
                    ValueRef::Text(v) | ValueRef::Blob(v) => String::from_utf8_lossy(v).into(),
                };
                row.insert(column.clone(), value);
            }
            let name = table(t.name).name;
            all.insert((name, r.get(0).map_err(sql)?), Value::Object(row).to_string());
        }
    }
    Ok(all)
}

fn all_rows(db: &Connection) -> Res<Rows> {
    read_rows(db, LIST.iter().chain(DONE))
}

/// The list that a plan stands for, as rows.
fn rows_of(plan: &Snapshot) -> Rows {
    let mut all = Rows::new();
    for (n, i) in plan.items.iter().enumerate() {
        all.insert(("item", i.key.clone()), json!({ "key": i.key, "seq": n, "data": encode(i) }).to_string());
    }
    for l in &plan.lines {
        all.insert(("line", format!("{}\n{}", l.parent, l.child)), encode(l));
    }
    for (n, o) in plan.orders.iter().enumerate() {
        all.insert(("works_order", o.key.clone()), json!({ "key": o.key, "seq": n, "current": 1, "data": encode(o) }).to_string());
    }
    let facts = Facts { name: plan.name.clone(), root: plan.root.clone(), tracker: plan.tracker.clone(), commit: plan.commit.clone(), stages: plan.stages.clone() };
    all.insert(("project", "1".into()), json!({ "id": 1, "data": encode(&facts) }).to_string());
    all
}

fn base_key((table, key): &Key) -> Key {
    ("base", format!("{table}\n{key}"))
}

fn base_row((table, key): &Key, row: &str) -> String {
    json!({ "tbl": table, "key": key, "data": row }).to_string()
}

fn read_base(db: &Connection) -> Res<Rows> {
    let all = rows(db, "SELECT tbl, key, data FROM base ORDER BY rowid", |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(all.into_iter().map(|(t, key, data)| ((table(&t).name, key), data)).collect())
}

/// Writes one row, or takes it away. Whichever way the list changes, what the user bought or began stays:
/// a part that was bought or given a model, and the parts and steps of an order that has been started.
fn put(tx: &Transaction, key: &Key, row: Option<&str>) -> Res<()> {
    const KEPT: &str = "(SELECT item FROM purchase UNION SELECT item FROM model)";
    let run = |text: &str, values: &[&dyn rusqlite::ToSql]| tx.execute(text, values).map_err(sql);
    let (t, k) = (table(key.0), &key.1);
    let started = || started(tx).map(|s| s.contains(k));
    let Some(row) = row else {
        match t.name {
            "item" => {
                run(&format!("UPDATE item SET seq = -1 WHERE key = ?1 AND key IN {KEPT}"), &[k])?;
                run(&format!("DELETE FROM item WHERE key = ?1 AND key NOT IN {KEPT}"), &[k])?;
            }
            "works_order" if started()? => _ = run("UPDATE works_order SET current = 0 WHERE key = ?1", &[k])?,
            _ => _ = run(&format!("DELETE FROM {} WHERE {} = ?1", t.name, t.key()), &[k])?,
        }
        return Ok(());
    };
    let row: serde_json::Map<String, Value> = json(row)?;
    if t.name == "works_order" {
        run("INSERT INTO order_number (key) SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM order_number WHERE key = ?1)", &[k])?;
        if started()? && run("UPDATE works_order SET seq = ?2, current = ?3 WHERE key = ?1", &[k, &row["seq"].as_i64(), &row["current"].as_i64()])? > 0 {
            return Ok(());
        }
    }
    let names: Vec<String> = row.keys().map(|c| format!("\"{}\"", c.replace('"', ""))).collect();
    let marks = vec!["?"; names.len()].join(", ");
    let set: Vec<_> = names.iter().map(|c| format!("{c} = excluded.{c}")).collect();
    let values = row.values().map(|v| match v {
        Value::Null => rusqlite::types::Value::Null,
        Value::Number(n) => n.as_i64().map_or_else(|| n.as_f64().into(), Into::into),
        Value::String(s) => s.clone().into(),
        v => v.to_string().into(),
    });
    // Not INSERT OR REPLACE, which would move the row to the end of the list.
    let text = format!("INSERT INTO {} ({}) VALUES ({marks}) ON CONFLICT ({}) DO UPDATE SET {}", t.name, names.join(", "), t.key.join(", "), set.join(", "));
    tx.execute(&text, rusqlite::params_from_iter(values)).map_err(sql)?;
    Ok(())
}

/// Orders that have been started or done.
fn started(db: &Connection) -> Res<HashSet<String>> {
    Ok(rows(db, "SELECT key FROM order_state WHERE status != 'open'", |r| r.get(0))?.into_iter().collect())
}

fn data<T: serde::de::DeserializeOwned>(row: &str) -> Option<T> {
    #[derive(Deserialize)]
    struct Row {
        data: String,
    }
    serde_json::from_str(&serde_json::from_str::<Row>(row).ok()?.data).ok()
}

/// Whether the plan has it. What isn't is only kept because it was bought or started.
fn is_listed((table, _): &Key, row: &str) -> bool {
    let row: Value = serde_json::from_str(row).unwrap_or_default();
    match *table {
        "item" => row["seq"].as_i64() >= Some(0),
        "works_order" => row["current"] != 0,
        _ => true,
    }
}

/// Whether two rows say the same, apart from their places in the list and how the text is written.
fn same(key: &Key, a: Option<&String>, b: Option<&String>) -> bool {
    fn both<T: serde::de::DeserializeOwned + PartialEq>(a: &str, b: &str) -> bool {
        data::<T>(a).zip(data(b)).is_some_and(|(a, b)| a == b)
    }
    let (Some(a), Some(b)) = (a, b) else { return a.is_none() && b.is_none() };
    a == b
        || match key.0 {
            "item" => both::<Item>(a, b) && is_listed(key, a) == is_listed(key, b),
            "works_order" => both::<Order>(a, b) && is_listed(key, a) == is_listed(key, b),
            "project" => both::<Facts>(a, b),
            "line" => json::<Line>(a).ok().zip(json::<Line>(b).ok()).is_some_and(|(a, b)| (a.qty - b.qty).abs() < 1e-9),
            _ => false,
        }
}

/// Whether the list is still exactly the built-in plan.
pub(crate) fn is_untouched(db: &Connection) -> Res<bool> {
    let (now, base) = (read_rows(db, LIST[..3].iter())?, read_base(db)?);
    Ok(now.keys().chain(base.keys().filter(|k| k.0 != "project")).all(|k| same(k, now.get(k), base.get(k))))
}

// ------------------------------------------------------------------ a newer built-in plan

/// How the list would be with a newer built-in plan.
struct Merge {
    rows: Rows,
    /// Each row that the newer plan has otherwise than the older, and whether it stays because the user changed it.
    differs: Vec<(Key, bool)>,
}

/// What belongs together: what goes into a made part, and the orders that make it. If the user changed one of
/// those, the rest stays too, or the quantities wouldn't agree.
fn group((table, key): &Key, row: &str) -> String {
    match *table {
        "line" => key.split('\n').next().unwrap_or_default().into(),
        "works_order" => data::<Order>(row).and_then(|o| o.item).unwrap_or(format!("order {key}")),
        _ => format!("{table} {key}"),
    }
}

/// The parts and orders that a row refers to.
fn refers((table, key): &Key, row: &str) -> Vec<Key> {
    let part = |k: &str| ("item", k.to_string());
    match *table {
        "line" => key.split('\n').map(part).collect(),
        "item" => data::<Item>(row).and_then(|i| i.gate).map(|g| ("works_order", g)).into_iter().collect(),
        "works_order" => data::<Order>(row).map_or(vec![], |o| {
            let parts = o.item.iter().chain(o.parts.keys()).chain(o.needs.keys()).map(|k| part(k));
            parts.chain(o.after.iter().map(|a| ("works_order", a.clone()))).collect()
        }),
        _ => vec![],
    }
}

fn dangling(rows: &Rows) -> Vec<Key> {
    rows.iter().flat_map(|(k, row)| refers(k, row)).filter(|k| !rows.contains_key(k)).collect()
}

/// `now` with what changed from `base` to `new`, except where the user changed it too.
fn merge(now: &Rows, base: &Rows, new: &Rows, started: &HashSet<String>) -> Merge {
    let listed = |k: &Key| now.get(k).filter(|row| is_listed(k, row));
    let every: indexmap::IndexSet<&Key> = new.keys().chain(base.keys()).chain(now.keys()).filter(|k| k.0 != "base").collect();
    let of = |k: &Key| [now, new, base].iter().find_map(|r| r.get(k)).map(|row| group(k, row)).unwrap_or_default();
    let own: HashSet<String> = every.iter().filter(|k| k.0 != "project" && !same(k, listed(k), base.get(**k))).map(|k| of(k)).collect();
    let mut merge = Merge { rows: now.clone(), differs: vec![] };
    for k in every {
        let to = new.get(k);
        if same(k, base.get(k), to) || same(k, listed(k), to) {
            continue;
        }
        let kept = own.contains(&of(k));
        merge.differs.push((k.clone(), kept));
        match to {
            _ if kept => {}
            // It goes on as it was begun.
            Some(_) if k.0 == "works_order" && started.contains(&k.1) && now.contains_key(k) => merge.differs.last_mut().expect("just added").1 = true,
            None if k.0 == "works_order" && started.contains(&k.1) => {}
            Some(row) => _ = merge.rows.insert(k.clone(), row.clone()),
            None => _ = merge.rows.shift_remove(k),
        }
    }
    // What one side took out can be in use by what the other put in.
    let faults = dangling(now);
    loop {
        let back: Vec<_> = dangling(&merge.rows).into_iter().filter(|k| !faults.contains(k)).filter_map(|k| Some((k.clone(), new.get(&k).or(now.get(&k))?.clone()))).collect();
        if back.is_empty() {
            return merge;
        }
        for (k, row) in back {
            if now.contains_key(&k) {
                merge.differs.iter_mut().filter(|(d, _)| *d == k).for_each(|(_, kept)| *kept = true);
            } else if !merge.differs.iter().any(|(d, _)| *d == k) {
                merge.differs.push((k.clone(), false));
            } else {
                merge.differs.iter_mut().filter(|(d, _)| *d == k).for_each(|(_, kept)| *kept = false);
            }
            merge.rows.insert(k, row);
        }
    }
}

/// What the built-in plan would change, if it is another one than was last taken on.
fn offer(db: &Connection, plan: Option<&Snapshot>) -> Res<Option<Offer>> {
    let Some(plan) = plan else { return Ok(None) };
    let (base, new) = (read_base(db)?, rows_of(plan));
    // Only another commit isn't worth a question.
    if new.keys().chain(base.keys()).filter(|k| k.0 != "project").all(|k| same(k, base.get(k), new.get(k))) {
        return Ok(None);
    }
    let now = read_rows(db, LIST[..4].iter())?;
    let merge = merge(&now, &base, &new, &started(db)?);
    let names = Names::of([&now, &new, &base]);
    // Where the user's own stays, what the plan changed is what there is to tell.
    let was = |k: &Key, kept: bool| if kept { base.get(k) } else { now.get(k).filter(|row| is_listed(k, row)) };
    let differs: Vec<_> = merge.differs.iter().filter_map(|(k, kept)| names.differs(k, was(k, *kept), new.get(k), *kept)).collect();
    let refused = get(db, "refused_plan")?.and_then(|text| json::<Snapshot>(&text).ok()).is_some_and(|p| p == *plan);
    Ok((!differs.is_empty()).then(|| Offer { commit: plan.commit.clone(), refused, differs }))
}

fn take_on(tx: &Transaction, plan: &Snapshot) -> Res<()> {
    let (now, base, new) = (read_rows(tx, LIST[..4].iter())?, read_base(tx)?, rows_of(plan));
    let merge = merge(&now, &base, &new, &started(tx)?);
    for (k, row) in merge.rows.iter().filter(|(k, row)| now.get(*k) != Some(*row)) {
        put(tx, k, Some(row))?;
    }
    for k in now.keys().filter(|k| !merge.rows.contains_key(*k)) {
        put(tx, k, None)?;
    }
    // An order that was begun and is no longer in the plan.
    for (k, _) in merge.differs.iter().filter(|(k, kept)| !kept && k.0 == "works_order" && !new.contains_key(k)) {
        put(tx, k, None)?;
    }
    for k in new.keys().chain(base.keys()).filter(|k| !same(k, base.get(*k), new.get(*k))) {
        put(tx, &base_key(k), new.get(k).map(|row| base_row(k, row)).as_deref())?;
    }
    renumber(tx, "item", "seq >= 0", &new)?;
    renumber(tx, "works_order", "current = 1", &new)?;
    set(tx, "refused_plan", None)
}

/// Puts a table in the order of the plan. What only the user has stays behind what it was behind.
fn renumber(tx: &Transaction, table: &'static str, listed: &str, new: &Rows) -> Res<()> {
    let now: Vec<String> = rows(tx, &format!("SELECT key FROM {table} WHERE {listed} ORDER BY seq, rowid"), |r| r.get(0))?;
    let has: HashSet<&String> = now.iter().collect();
    let mut order: Vec<&String> = new.keys().filter(|k| k.0 == table && has.contains(&k.1)).map(|k| &k.1).collect();
    for (n, key) in now.iter().enumerate().filter(|(_, key)| !new.contains_key(&(table, key.to_string()))) {
        let at = n.checked_sub(1).and_then(|b| order.iter().position(|k| **k == now[b])).map_or(0, |b| b + 1);
        order.insert(at, key);
    }
    for (n, key) in order.iter().enumerate() {
        tx.execute(&format!("UPDATE {table} SET seq = ?2 WHERE key = ?1"), params![key, n as i64]).map_err(sql)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ the history

/// Writes down what became other than `before`. Nothing if nothing did.
fn note(tx: &Transaction, by: By, what: &str, before: &Rows) -> Res<()> {
    let after = all_rows(tx)?;
    let keys: indexmap::IndexSet<&Key> = before.keys().chain(after.keys()).collect();
    let changed: Vec<_> = keys.into_iter().filter(|k| !same(k, before.get(*k), after.get(*k))).collect();
    if changed.is_empty() {
        return Ok(());
    }
    let by = serde_json::to_value(by).expect("plain data");
    tx.execute("INSERT INTO history (at, by, what) VALUES (strftime('%Y-%m-%d %H:%M', 'now', 'localtime'), ?1, ?2)", params![by.as_str(), what]).map_err(sql)?;
    let entry = tx.last_insert_rowid();
    for k in changed {
        tx.execute("INSERT INTO history_row VALUES (?1, ?2, ?3, ?4, ?5)", params![entry, k.0, k.1, before.get(k), after.get(k)]).map_err(sql)?;
    }
    Ok(())
}

fn history(db: &Connection) -> Res<Vec<Entry>> {
    type Change = (Key, Option<String>, Option<String>);
    let mut changes: HashMap<i64, Vec<Change>> = HashMap::new();
    let mut names = Names::of([&read_rows(db, LIST[..3].iter())?]);
    let list = "SELECT entry, tbl, key, before, after FROM history_row WHERE tbl IN ('item', 'line', 'works_order') ORDER BY rowid";
    for (entry, name, key, before, after) in
        rows(db, list, |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?)))?
    {
        let key = (table(&name).name, key);
        for row in [&after, &before].into_iter().flatten() {
            names.add(&key, row);
        }
        changes.entry(entry).or_default().push((key, before, after));
    }
    let mut all =
        rows(db, "SELECT id, at, by, what FROM history ORDER BY id DESC", |r| Ok(Entry { id: r.get(0)?, at: r.get(1)?, by: r.get(2)?, what: r.get(3)?, differs: vec![] }))?;
    for e in &mut all {
        let of = changes.remove(&e.id).unwrap_or_default();
        e.differs = of.iter().filter_map(|(k, before, after)| names.differs(k, before.as_ref(), after.as_ref(), false)).collect();
    }
    Ok(all)
}

/// Undoes the list's part of an entry and of all later ones. Says whether that undid a newer built-in plan.
fn go_back(tx: &Transaction, before: i64) -> Res<bool> {
    let mut statement = tx.prepare("SELECT tbl, key, before FROM history_row WHERE entry >= ?1 ORDER BY entry DESC").map_err(sql)?;
    let undone = statement.query_map([before], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))).map_err(sql)?;
    // The oldest is the last to say how a row was.
    let mut was: IndexMap<Key, Option<String>> = IndexMap::new();
    for row in undone {
        let (name, key, row) = row.map_err(sql)?;
        if LIST.iter().any(|t| t.name == name) {
            was.insert((table(&name).name, key), row);
        }
    }
    if was.is_empty() {
        return Err("The list is already as it was then.".into());
    }
    for (key, row) in &was {
        put(tx, key, row.as_deref())?;
    }
    Ok(was.keys().any(|k| k.0 == "base"))
}

/// What things are called, for people.
#[derive(Default)]
struct Names(HashMap<Key, String>);

impl Names {
    /// The first that knows a name gives it.
    fn of<const N: usize>(from: [&Rows; N]) -> Self {
        let mut names = Self::default();
        for (k, row) in from.into_iter().flatten() {
            names.add(k, row);
        }
        names
    }

    fn add(&mut self, key: &Key, row: &str) {
        let name = match key.0 {
            "item" => data::<Item>(row).map(|i| i.name),
            "works_order" => data::<Order>(row).map(|o| o.name),
            _ => None,
        };
        if let Some(name) = name {
            self.0.entry(key.clone()).or_insert(name);
        }
    }

    fn get(&self, table: &'static str, key: &str) -> String {
        self.0.get(&(table, key.to_string())).cloned().unwrap_or_else(|| format!("`{key}`"))
    }

    fn differs(&self, key: &Key, before: Option<&String>, after: Option<&String>, kept: bool) -> Option<Differs> {
        fn plain<T: serde::de::DeserializeOwned + Serialize>(row: &str) -> Value {
            data::<T>(row).and_then(|v| serde_json::to_value(v).ok()).unwrap_or_default()
        }
        let (kind, name, read): (_, _, fn(&str) -> Value) = match key.0 {
            "item" => ("part", self.get("item", &key.1), plain::<Item>),
            "works_order" => ("order", self.get("works_order", &key.1), plain::<Order>),
            "line" => {
                let (parent, child) = key.1.split_once('\n')?;
                ("line", format!("{} in {}", self.get("item", child), self.get("item", parent)), |row| json(row).unwrap_or_default())
            }
            _ => return None,
        };
        let how = match (before, after) {
            (None, Some(_)) => How::Added,
            (Some(_), None) => How::Removed,
            _ => How::Changed,
        };
        let detail = before.zip(after).map(|(a, b)| if is_listed(key, a) != is_listed(key, b) { "in the plan or not".into() } else { fields(&read(a), &read(b)) });
        Some(Differs { kind, name, how, detail: detail.unwrap_or_default(), kept })
    }
}

/// Which fields differ. Short ones with what they were and are.
fn fields(a: &Value, b: &Value) -> String {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else { return String::new() };
    let short = |v: &Value| match v {
        Value::Null => Some("none".to_string()),
        Value::String(s) if s.is_empty() => Some("none".into()),
        Value::String(s) if s.chars().count() <= 40 => Some(s.clone()),
        Value::Number(n) => Some(n.as_f64().map_or(n.to_string(), |n| n.to_string())),
        Value::Bool(v) => Some(if *v { "yes" } else { "no" }.into()),
        _ => None,
    };
    let word = |k: &str| match k {
        "qty" => "quantity".to_string(),
        "mpn" => "part number".into(),
        "url" => "link".into(),
        k => k.replace('_', " "),
    };
    let other = b.iter().filter(|(k, v)| a.get(*k) != Some(v));
    let told = other.map(|(k, v)| match a.get(k).and_then(short).zip(short(v)) {
        Some((was, is)) => format!("{}: {was} → {is}", word(k)),
        None => word(k),
    });
    told.collect::<Vec<_>>().join("; ")
}

/// A change in plain words, for the history. None for what isn't about the project.
fn sentence(tx: &Transaction, now: &State, change: &Change) -> Res<Option<String>> {
    let order = |key: &str| now.orders.iter().find(|o| o.order.key == key).map_or(key.to_string(), OrderView::title);
    let item = |key: &str| now.items.iter().find(|i| i.item.key == key).map_or(key, |i| &i.item.name).to_string();
    let several = |keys: Vec<&String>| {
        let names: Vec<_> = keys.iter().take(3).map(|k| item(k)).collect();
        if keys.len() > 3 { format!("{} and {} more", names.join(", "), keys.len() - 3) } else { names.join(", ") }
    };
    let bought = |ids: &[i64]| several(now.purchases.iter().filter(|p| ids.contains(&p.id)).map(|p| &p.item).collect());
    Ok(Some(match change {
        Change::Start { order: o } => format!("Started {}", order(o)),
        Change::Finish { order: o } => format!("Finished {}", order(o)),
        Change::Reopen { order: o } => format!("Put {} back to not started", order(o)),
        Change::Step { order: o, step, done: true } => format!("Ticked “{step}” of {}", order(o)),
        Change::Step { order: o, step, .. } => format!("Took the tick off “{step}” of {}", order(o)),
        Change::Note { order: o, .. } => format!("Changed the notes of {}", order(o)),
        Change::Price { item: i, price: Some(price), .. } => format!("Set the price of {} to £{}", item(i), if *price < 1.0 { price.to_string() } else { format!("{price:.2}") }),
        Change::Price { item: i, .. } => format!("Removed the price of {}", item(i)),
        Change::Source { item: i, id, quote, .. } => format!("{} a source of {}: {quote}", if id.is_some() { "Changed" } else { "Added" }, item(i)),
        Change::RemoveSource { item: i, .. } => format!("Removed a source of {}", item(i)),
        Change::PreferSource { item: i, .. } => format!("Chose another source for {}", item(i)),
        Change::Searched { item: i, note: Some(_) } => format!("Looked for {} and found nothing", item(i)),
        Change::Searched { item: i, .. } => format!("{} is to be looked for again", item(i)),
        Change::Buy { lines, .. } => format!("Bought {}", several(lines.iter().map(|l| &l.item).collect())),
        Change::Arrive { ids, .. } => format!("Arrived: {}", bought(ids)),
        Change::Unbuy { id } => format!("Removed a purchase of {}", bought(&[*id])),
        // A setting of this computer.
        Change::Folder { .. } => return Ok(None),
        Change::AddModel { item: i, .. } => format!("Added a model file to {}", item(i)),
        Change::RemoveModel { id } => {
            let of = now.items.iter().find(|i| i.models.iter().any(|m| m.id == Some(*id)));
            format!("Removed a model file of {}", of.map_or("a part", |i| &i.item.name))
        }
        Change::Edit { .. } => unreachable!("they say it themselves"),
        Change::Plan { take: true } => format!("Took on the new built-in plan, {}", now.offer.as_ref().map_or("", |o| &o.commit)),
        // It changes nothing in the list.
        Change::Plan { .. } => return Ok(None),
        Change::Restore { before } => {
            let what: Option<(String, String)> = tx.query_row("SELECT at, what FROM history WHERE id = ?1", [before], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(sql)?;
            let (at, what) = what.ok_or("There is no such entry in the history.")?;
            format!("Took the list back to before {at}: {what}")
        }
    }))
}

fn encode<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("plain data")
}

fn rows<T>(db: &Connection, query: &str, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Res<Vec<T>> {
    let mut statement = db.prepare(query).map_err(sql)?;
    statement.query_map([], f).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)
}

fn state(db: &Connection, dir: Option<&Path>, built_in: Option<&Snapshot>) -> Res<State> {
    let facts: Option<String> = db.query_row("SELECT data FROM project", [], |r| r.get(0)).optional().map_err(sql)?;
    let facts: Facts = json(&facts.ok_or("There is no parts list yet.")?)?;
    let mut problems = Vec::new();
    let all_lines = rows(db, "SELECT parent, child, qty FROM line ORDER BY rowid", |r| Ok(Line { parent: r.get(0)?, child: r.get(1)?, qty: r.get(2)? }))?;
    let purchases = rows(db, "SELECT id, item, qty, paid, supplier, ordered_on, arrived_on FROM purchase ORDER BY ordered_on, id", |r| {
        Ok(Purchase { id: r.get(0)?, item: r.get(1)?, qty: r.get(2)?, paid: r.get(3)?, supplier: r.get(4)?, ordered_on: r.get(5)?, arrived_on: r.get(6)? })
    })?;
    let mut kept = sources::Kept::read(db)?;
    let ticks: HashSet<(String, String)> = rows(db, "SELECT key, step FROM step_done", |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let folder: Option<String> = db.query_row("SELECT value FROM setting WHERE key = 'folder'", [], |r| r.get(0)).optional().map_err(sql)?;
    let mut added: HashMap<String, Vec<ModelView>> = HashMap::new();
    for (id, item, name, extension) in
        rows(db, "SELECT id, item, name, extension FROM model ORDER BY id DESC", |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?)))?
    {
        let file = dir.map(|d| d.join(format!("{id}.{extension}")));
        added.entry(item).or_default().push(seen(ModelView { id: Some(id), name, ..Default::default() }, file));
    }
    let raw = rows(
        db,
        "SELECT o.data, o.current, n.number, coalesce(s.status, 'open'), s.started_on, s.done_on, coalesce(s.note, '')
         FROM works_order o JOIN order_number n USING (key) LEFT JOIN order_state s USING (key) ORDER BY o.current DESC, o.seq",
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
    )?;
    let mut orders = Vec::new();
    for (data, current, number, status, started_on, done_on, my_note) in raw {
        let order: Order = match json(&data) {
            Ok(order) => order,
            Err(e) => {
                problems.push(Problem::new(format!("WO-{number:03} can't be read, so it isn't shown. {e}")));
                continue;
            }
        };
        let ticked = order.steps.iter().map(|s| ticks.contains(&(order.key.clone(), s.clone()))).collect();
        let status = match status.as_str() {
            "done" => Status::Done,
            "started" => Status::Started,
            _ => Status::Waiting,
        };
        orders.push(OrderView { order, number, status, started_on, done_on, my_note, ticked, waits: vec![], no_source: vec![], dropped: !current });
    }
    // An order that was added, or put in another stage, goes to the end of its stage.
    orders.sort_by_key(|o| (o.dropped, facts.stages.iter().position(|s| *s == o.order.stage)));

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
    for (key, data, seq) in rows(db, "SELECT key, data, seq FROM item ORDER BY seq < 0, seq", |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
        let mut item: Item = match json(&data) {
            Ok(item) => item,
            Err(e) => {
                problems.push(Problem::new(format!("The part `{key}` can't be read, so it isn't shown. {e}")));
                continue;
            }
        };
        let (sources, sourcing, searched) = kept.of(&mut item);
        let of_plan = item.models.iter().map(|m| {
            let view = ModelView { name: m.file.clone(), parts: m.parts.clone(), ..Default::default() };
            seen(view, folder.as_ref().map(|f| Path::new(f).join(&m.file)))
        });
        let models = added.remove(&item.key).unwrap_or_default().into_iter().chain(of_plan).collect();
        let k = item.key.as_str();
        let needed = of(&used_up, k).max(of(&most, k));
        let short = needed - of(&bought, k);
        let packs_to_buy = if item.made || short <= NEAR { 0.0 } else { (short / item.pack - NEAR).ceil() };
        items.push(ItemView {
            needed,
            bought: of(&bought, k),
            arrived: of(&arrived, k),
            free: of(&arrived, k) - of(&taken, k),
            packs_to_buy,
            released: item.gate.as_ref().is_none_or(|g| done.contains(g)),
            cost: Cost::default(),
            dropped: seq < 0,
            models,
            no_source: packs_to_buy > 0.0 && matches!(sourcing, Some(Sourcing::NoShop | Sourcing::NothingFound)),
            sources,
            sourcing,
            searched,
            item,
        });
    }
    let held: HashSet<&str> = orders.iter().filter(|o| !o.order.hold.is_empty()).filter_map(|o| o.order.item.as_deref()).collect();
    let costs = costs(&items, &all_lines, &held);
    for i in &mut items {
        i.cost = costs[&i.item.key];
    }

    let by_key: HashMap<&str, &ItemView> = items.iter().map(|i| (i.item.key.as_str(), i)).collect();
    let known: HashSet<String> = orders.iter().map(|o| o.order.key.clone()).collect();
    for o in orders.iter_mut().filter(|o| o.status == Status::Waiting) {
        let hold = (!o.order.hold.is_empty()).then(|| Wait::Hold { text: o.order.hold.clone() });
        let after =
            o.order.after.iter().filter(|a| !done.contains(*a)).map(|a| if known.contains(a) { Wait::Order { order: a.clone() } } else { Wait::Missing { key: a.clone() } });
        let gone = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| !by_key.contains_key(k.as_str())).map(|k| Wait::Missing { key: k.clone() });
        let short = |k: &String, q: f64, have: f64| {
            (have < q - NEAR).then(|| Wait::Part { item: k.clone(), short: q - have, coming: of(&bought, k) - if by_key[k.as_str()].item.made { 0.0 } else { of(&arrived, k) } })
        };
        // What isn't used up only has to have arrived once.
        let parts = o.order.parts.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.free));
        let needs = o.order.needs.iter().filter_map(|(k, q)| short(k, *q, by_key.get(k.as_str())?.arrived));
        o.no_source = o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| by_key.get(k.as_str()).is_some_and(|i| i.no_source)).cloned().collect();
        o.waits = hold.into_iter().chain(after).chain(parts).chain(needs).chain(gone).collect();
        if o.waits.is_empty() {
            o.status = Status::Ready;
        }
    }

    let mut money =
        Money { spent: purchases.iter().filter_map(|p| p.paid).fold(0.0, |a, b| a + b), paid_unknown: purchases.iter().filter(|p| p.paid.is_none()).count(), ..Default::default() };
    for i in items.iter().filter(|i| i.packs_to_buy > 0.0) {
        match i.item.price {
            Some(p) => money.to_spend += p * i.packs_to_buy,
            None if i.is_foreign() => money.foreign += 1,
            None => money.unpriced += 1,
        }
    }
    money.undesigned = orders.iter().filter(|o| !o.dropped && !o.order.hold.is_empty()).count();
    money.spent_complete = money.paid_unknown == 0;
    money.to_spend_complete = money.unpriced == 0 && money.foreign == 0 && money.undesigned == 0;

    let (lines, circles) = without_circles(all_lines);
    let list = List { items: by_key, orders: &orders, lines: &lines, purchases: &purchases, root: &facts.root };
    problems.extend(list.missing());
    problems.extend(circles.iter().map(|circle| list.part_of_itself(circle)));
    problems.extend(list.stuck());
    problems.extend(missing_models(&items, folder.as_deref(), dir.is_some()));
    let offer = offer(db, built_in)?;
    let no_source = items.iter().filter(|i| i.no_source).count();
    Ok(State {
        name: facts.name,
        root: facts.root,
        tracker: facts.tracker,
        commit: facts.commit,
        folder,
        stages: facts.stages,
        items,
        lines,
        orders,
        purchases,
        money,
        no_source,
        problems,
        offer,
    })
}

// ------------------------------------------------------------------ what is wrong with the list

const CORRECT_IT: &str = "Correct the list, or go back to an earlier version of it in History.";

impl Problem {
    fn new(text: String) -> Self {
        Self { text, todo: CORRECT_IT.into(), item: None, order: None, short: false }
    }
}

impl OrderView {
    /// `WO-012 Frame`
    pub fn title(&self) -> String {
        format!("WO-{:03} {}", self.number, self.order.name)
    }
}

/// Leaves out the lines that would make a part a part of itself, so that whoever follows the lines gets to an end.
/// Also gives the way round of each.
fn without_circles(lines: Vec<Line>) -> (Vec<Line>, Vec<Vec<String>>) {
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

struct List<'a> {
    items: HashMap<&'a str, &'a ItemView>,
    orders: &'a [OrderView],
    lines: &'a [Line],
    purchases: &'a [Purchase],
    root: &'a str,
}

impl List<'_> {
    fn item(&self, key: &str) -> String {
        self.items.get(key).map_or(format!("`{key}`"), |i| i.item.name.clone())
    }

    /// What is referred to and isn't there.
    fn missing(&self) -> Vec<Problem> {
        let mut all = Vec::new();
        let gone = |key: &str| !self.items.contains_key(key);
        let about = |key: &str| self.items.get(key).map(|i| i.item.key.clone());
        if gone(self.root) {
            all.push(Problem::new(format!("The whole build, `{}`, isn't in the parts list.", self.root)));
        }
        for l in self.lines {
            if gone(&l.child) {
                all.push(Problem { item: about(&l.parent), ..Problem::new(format!("{} contains `{}`, which isn't in the parts list.", self.item(&l.parent), l.child)) });
            }
            if gone(&l.parent) {
                all.push(Problem { item: about(&l.child), ..Problem::new(format!("{} goes into `{}`, which isn't in the parts list.", self.item(&l.child), l.parent)) });
            }
        }
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        for o in self.orders {
            let about = |text: String| Problem { order: Some(o.order.key.clone()), ..Problem::new(text) };
            for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(|k| gone(k)) {
                all.push(about(format!("{} needs `{k}`, which isn't in the parts list.", o.title())));
            }
            if let Some(k) = o.order.item.as_ref().filter(|k| gone(k)) {
                all.push(about(format!("{} makes `{k}`, which isn't in the parts list.", o.title())));
            }
            let retired = |k: &&String| self.items.get(k.as_str()).is_some_and(|i| i.item.retired);
            if !matches!(o.status, Status::Started | Status::Done) {
                for k in o.order.parts.keys().chain(o.order.needs.keys()).filter(retired) {
                    all.push(about(format!("{} takes {}, which is retired.", o.title(), self.item(k))));
                }
            }
            for k in o.order.after.iter().filter(|k| !known.contains(k.as_str())) {
                all.push(about(format!("{} waits for the works order `{k}`, which isn't there.", o.title())));
            }
        }
        for i in self.items.values().filter(|i| i.item.gate.as_deref().is_some_and(|g| !known.contains(g))) {
            let gate = i.item.gate.as_deref().unwrap_or_default();
            all.push(Problem { item: Some(i.item.key.clone()), ..Problem::new(format!("{} can only be bought after the works order `{gate}`, which isn't there.", i.item.name)) });
        }
        let bought: std::collections::BTreeSet<&str> = self.purchases.iter().map(|p| p.item.as_str()).filter(|k| gone(k)).collect();
        all.extend(bought.iter().map(|k| Problem::new(format!("You bought `{k}`, which isn't in the parts list."))));
        // From here on in the same order each time.
        all.sort_by(|a, b| (&a.order, &a.item, &a.text).cmp(&(&b.order, &b.item, &b.text)));
        all
    }

    fn part_of_itself(&self, circle: &[String]) -> Problem {
        let way: Vec<_> = circle.iter().map(|k| self.item(k)).collect();
        let text = format!("{} is part of itself: {}. The last step is left out, so its cost is too low.", way[0], way.join(" ▸ "));
        Problem { item: circle.first().filter(|k| self.items.contains_key(k.as_str())).cloned(), ..Problem::new(text) }
    }

    /// Orders that can never start, even with everything bought: they wait for each other, or too little is made.
    /// Does them one after the other. When that stops, names what is in the way and goes on as if it weren't.
    fn stuck(&self) -> Vec<Problem> {
        let begun = |o: &&OrderView| matches!(o.status, Status::Started | Status::Done);
        let known: HashSet<&str> = self.orders.iter().map(|o| o.order.key.as_str()).collect();
        let mut done: HashSet<&str> = self.orders.iter().filter(begun).map(|o| o.order.key.as_str()).collect();
        let mut left: Vec<&OrderView> = self.orders.iter().filter(|o| !begun(o)).collect();
        // What is free now, and what was ever there: things that aren't used up only have to have been made.
        let made = || self.items.values().filter(|i| i.item.made).map(|i| i.item.key.as_str());
        let mut stock: HashMap<&str, f64> = made().map(|k| (k, self.items[k].free)).collect();
        let mut ever: HashMap<&str, f64> = made().map(|k| (k, self.items[k].arrived)).collect();
        fn finish<'a>(o: &'a OrderView, stock: &mut HashMap<&'a str, f64>, ever: &mut HashMap<&'a str, f64>) {
            for all in [stock, ever] {
                *all.entry(o.order.item.as_deref().unwrap_or_default()).or_default() += o.order.qty;
            }
        }
        for o in self.orders.iter().filter(|o| o.status == Status::Started) {
            finish(o, &mut stock, &mut ever);
        }
        let mut all = Vec::new();
        loop {
            // The orders that one waits for, and the parts of which too few are made.
            let blocked = |o: &OrderView, left: &[&OrderView], done: &HashSet<&str>, stock: &HashMap<&str, f64>, ever: &HashMap<&str, f64>| {
                let open = |k: &str| known.contains(k) && !done.contains(k);
                let mut by: Vec<String> = o.order.after.iter().filter(|a| open(a)).cloned().collect();
                let mut short = Vec::new();
                for (k, q, have) in o.order.parts.iter().map(|(k, q)| (k, q, stock)).chain(o.order.needs.iter().map(|(k, q)| (k, q, ever))) {
                    let Some(i) = self.items.get(k.as_str()) else { continue };
                    let have = have.get(k.as_str()).copied().unwrap_or(0.0);
                    if !i.item.made {
                        by.extend(i.item.gate.iter().filter(|g| open(g)).cloned());
                    } else if have < q - NEAR {
                        let makers: Vec<_> = left.iter().filter(|m| m.order.item.as_ref() == Some(k)).map(|m| m.order.key.clone()).collect();
                        if makers.is_empty() {
                            short.push((k.clone(), *q, have));
                        }
                        by.extend(makers);
                    }
                }
                (by, short)
            };
            let before = left.len();
            let mut at = 0;
            while let Some(&o) = left.get(at) {
                let (by, short) = blocked(o, &left, &done, &stock, &ever);
                if !by.is_empty() || !short.is_empty() {
                    at += 1;
                    continue;
                }
                for (k, q) in &o.order.parts {
                    stock.entry(k).and_modify(|s| *s -= q);
                }
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.remove(at);
            }
            let Some(&first) = left.first() else { return all };
            if left.len() < before {
                continue;
            }
            let mut path = vec![first];
            let through = loop {
                let last = path[path.len() - 1];
                let (by, short) = blocked(last, &left, &done, &stock, &ever);
                let next = by.first().and_then(|k| left.iter().find(|o| o.order.key == *k));
                let Some(&next) = next else {
                    let text = short.iter().map(|(k, q, have)| format!("{q} of {}, but the works orders leave {}", self.item(k), have.max(0.0))).collect::<Vec<_>>().join("; ");
                    all.push(Problem { order: Some(last.order.key.clone()), short: true, ..Problem::new(format!("{} can never start: it needs {text}.", last.title())) });
                    break vec![last];
                };
                if let Some(from) = path.iter().position(|o| o.order.key == next.order.key) {
                    let names: Vec<_> = path[from..].iter().chain([&next]).map(|o| o.title()).collect();
                    all.push(Problem {
                        order: Some(next.order.key.clone()),
                        ..Problem::new(format!("These works orders wait for each other, so none can start: {}.", names.join(" ▸ ")))
                    });
                    break path[from..].to_vec();
                }
                path.push(next);
            };
            for o in through {
                finish(o, &mut stock, &mut ever);
                done.insert(&o.order.key);
                left.retain(|l| l.order.key != o.order.key);
            }
        }
    }
}

/// `kept`: whether JobView has a folder for the user's own files.
fn missing_models(items: &[ItemView], folder: Option<&str>, kept: bool) -> Vec<Problem> {
    let mut all = Vec::new();
    let there = folder.is_some_and(|f| Path::new(f).is_dir());
    if let Some(folder) = folder.filter(|_| !there) {
        let todo = "Click Project in the status bar and choose the folder again.".into();
        all.push(Problem { todo, ..Problem::new(format!("The folder with the project's files isn't there: {folder}.")) });
    }
    for i in items {
        for m in i.models.iter().filter(|m| m.path.is_none() && if m.id.is_some() { kept } else { there }) {
            let todo =
                if m.id.is_some() { "Remove it from the part and add the file again, or restore a backup." } else { "Bring your copy of the project's repository up to date." };
            all.push(Problem { todo: todo.into(), item: Some(i.item.key.clone()), ..Problem::new(format!("The model file {} of {} isn't there.", m.name, i.item.name)) });
        }
    }
    all
}

/// Fills in where a model's file is, if it is there.
fn seen(view: ModelView, file: Option<PathBuf>) -> ModelView {
    let Some((file, meta)) = file.and_then(|f| std::fs::metadata(&f).ok().filter(|m| m.is_file()).map(|m| (f, m))) else { return view };
    let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    ModelView { path: Some(file.to_string_lossy().into_owned()), version: format!("{changed}-{}", meta.len()), ..view }
}

/// `held`: made things without a finished design.
fn costs(items: &[ItemView], lines: &[Line], held: &HashSet<&str>) -> HashMap<String, Cost> {
    struct Tree<'a> {
        items: HashMap<&'a str, &'a ItemView>,
        parts: HashMap<&'a str, Vec<&'a Line>>,
        held: &'a HashSet<&'a str>,
    }
    #[derive(Default)]
    struct Sum<'a> {
        known: f64,
        unpriced: HashSet<&'a str>,
        foreign: HashSet<&'a str>,
        undesigned: HashSet<&'a str>,
    }
    fn sum<'a>(key: &'a str, tree: &Tree<'a>, path: &mut Vec<&'a str>) -> Sum<'a> {
        let mut all = Sum::default();
        // What isn't in the list has no known cost, and neither has a part of itself.
        if !tree.items.contains_key(key) || path.contains(&key) {
            all.unpriced.insert(key);
            return all;
        }
        if let Some(i) = tree.items.get(key).filter(|i| !i.item.made) {
            match i.item.price {
                Some(p) => all.known = p / i.item.pack,
                None if i.is_foreign() => _ = all.foreign.insert(key),
                None => _ = all.unpriced.insert(key),
            }
            return all;
        }
        if tree.held.contains(key) {
            all.undesigned.insert(key);
        }
        path.push(key);
        for l in tree.parts.get(key).into_iter().flatten() {
            let each = sum(&l.child, tree, path);
            all.known += each.known * l.qty;
            all.unpriced.extend(each.unpriced);
            all.foreign.extend(each.foreign);
            all.undesigned.extend(each.undesigned);
        }
        path.pop();
        all
    }
    let mut tree = Tree { items: items.iter().map(|i| (i.item.key.as_str(), i)).collect(), parts: HashMap::new(), held };
    for l in lines {
        tree.parts.entry(&l.parent).or_default().push(l);
    }
    let cost = |s: Sum| Cost { known: s.known, unpriced: s.unpriced.len(), foreign: s.foreign.len(), undesigned: s.undesigned.len() };
    items.iter().map(|i| (i.item.key.clone(), cost(sum(&i.item.key, &tree, &mut Vec::new())))).collect()
}

fn apply(tx: &Transaction, now: &State, change: Change, files: &mut Files, built_in: Option<&Snapshot>) -> Res<()> {
    let order = |key: &str| now.orders.iter().find(|o| o.order.key == key).ok_or("There is no such works order.");
    let item = |key: &str| now.items.iter().find(|i| i.item.key == key && !i.item.made).ok_or("There is no such bought part.");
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
            set_note(tx, &key, &text)?;
        }
        Change::Price { item: key, price, supplier, url } => {
            let i = item(&key)?;
            sources::save(tx, &i.item.key, &i.sources, i.sources.first().map(|s| s.id), Quote { shop: supplier, url, price, currency: POUNDS.into() }, false)?;
        }
        Change::Source { item: key, id, quote, first } => {
            let i = item(&key)?;
            sources::save(tx, &i.item.key, &i.sources, id, quote, first)?;
        }
        Change::RemoveSource { item: key, id } => sources::remove(tx, item(&key)?, id)?,
        Change::PreferSource { item: key, id } => sources::prefer(tx, item(&key)?, id)?,
        Change::Searched { item: key, note } => sources::searched(tx, item(&key)?, note)?,
        Change::Buy { lines, date, arrived } => {
            if lines.is_empty() {
                return Err("What did you buy?".into());
            }
            let date = day(tx, &date)?;
            for l in lines {
                let i = item(&l.item)?;
                if !(l.packs.is_finite() && l.packs > 0.0) {
                    return Err(format!("How many did you buy of {}?", i.item.name));
                }
                run(
                    "INSERT INTO purchase (item, qty, paid, supplier, ordered_on, arrived_on) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    &[&l.item, &(l.packs * i.item.pack), &amount(l.paid)?, &l.supplier, &date, &arrived.then_some(&date)],
                )?;
            }
        }
        Change::Arrive { ids, date } => {
            let date = day(tx, &date)?;
            for id in ids {
                if run("UPDATE purchase SET arrived_on = ?2 WHERE id = ?1 AND arrived_on IS NULL", &[&id, &date])? != 1 {
                    return Err("That purchase isn't on its way.".into());
                }
            }
        }
        Change::Unbuy { id } => {
            if run("DELETE FROM purchase WHERE id = ?1", &[&id])? != 1 {
                return Err("There is no such purchase.".into());
            }
        }
        Change::Folder { path } => {
            let folder = Path::new(&path);
            let mut files = now.items.iter().flat_map(|i| &i.item.models);
            if !folder.is_absolute() || !files.any(|m| folder.join(&m.file).is_file()) {
                return Err(format!("None of the model files of {} are in that folder.", now.name));
            }
            run("INSERT INTO setting VALUES ('folder', ?1) ON CONFLICT (key) DO UPDATE SET value = ?1", &[&path])?;
        }
        Change::AddModel { item: key, path } => {
            if !now.items.iter().any(|i| i.item.key == key) {
                return Err("There is no such part.".into());
            }
            files.add(tx, &key, &path)?;
        }
        Change::RemoveModel { id } => files.remove(tx, id)?,
        Change::Edit { .. } => unreachable!("see make"),
        Change::Plan { take } => {
            let plan = built_in.filter(|_| now.offer.is_some()).ok_or("There is no new built-in plan.")?;
            if take { take_on(tx, plan)? } else { set(tx, "refused_plan", Some(&encode(plan)))? }
        }
        Change::Restore { before } => {
            // Having just undone it, the user needn't be asked about it at once.
            if let (true, Some(plan)) = (go_back(tx, before)?, built_in) {
                set(tx, "refused_plan", Some(&encode(plan)))?;
            }
        }
    }
    Ok(())
}

fn amount(v: Option<f64>) -> Res<Option<f64>> {
    if v.is_none_or(|v| v.is_finite() && v >= 0.0) { Ok(v) } else { Err("That isn't an amount of money.".into()) }
}

/// The user's own notes on an order.
fn set_note(tx: &Transaction, order: &str, text: &str) -> Res<()> {
    tx.execute("INSERT INTO order_state (key, status, note) VALUES (?1, 'open', ?2) ON CONFLICT (key) DO UPDATE SET note = ?2", [order, text]).map_err(sql)?;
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
                "Source",
                "Price in another currency",
                "Other sources",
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
                    &v.sourcing_text(),
                    &v.sources.first().filter(|s| s.currency != POUNDS).and_then(|s| s.price.map(|p| quoted(p, &s.currency))).unwrap_or_default(),
                    &v.sources.iter().skip(1).map(Source::to_string).collect::<Vec<_>>().join("; "),
                ])
                .map_err(bad)?;
            }
        }
        "bom" => {
            out.write_record([
                "Level",
                "Part",
                "Part number",
                "Quantity",
                "In all",
                "Unit",
                "Known cost of one",
                "Parts without a price",
                "Priced in another currency",
                "Not designed yet",
            ])
            .map_err(bad)?;
            let mut stack: Vec<(usize, &str, f64, f64)> = state.items.iter().rev().filter(|i| i.item.trial).map(|i| (0, i.item.key.as_str(), 1.0, 1.0)).collect();
            stack.push((0, &state.root, 1.0, 1.0));
            while let Some((level, key, qty, all)) = stack.pop() {
                let Some(v) = names.get(key) else {
                    let text = format!("{key} (not in the parts list)");
                    out.write_record([&level.to_string(), &text, "", &qty.to_string(), &all.to_string(), "", "", "1", "0", "0"]).map_err(bad)?;
                    continue;
                };
                out.write_record([
                    level.to_string(),
                    v.item.name.clone(),
                    v.item.mpn.clone(),
                    qty.to_string(),
                    all.to_string(),
                    v.item.unit.clone(),
                    format!("{:.4}", v.cost.known),
                    v.cost.unpriced.to_string(),
                    v.cost.foreign.to_string(),
                    v.cost.undesigned.to_string(),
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
                        Wait::Missing { key } => format!("{key} (not in the list)"),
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `price` became `source`: sources.rs has the test of that.
    const EVERY: [&str; 8] = ["item", "line", "works_order", "order_number", "order_state", "step_done", "purchase", "model"];

    /// Everything in a table, as SQLite itself writes it.
    fn dump(db: &Connection, table: &str) -> Vec<String> {
        let mut columns = db.prepare(&format!("SELECT name FROM pragma_table_info('{table}')")).unwrap();
        let columns: Vec<String> = columns.query_map([], |r| r.get::<_, String>(0).map(|c| format!("quote({c})"))).unwrap().collect::<Result<_, _>>().unwrap();
        rows(db, &format!("SELECT {} FROM {table} ORDER BY rowid", columns.join(" || ',' || ")), |r| r.get(0)).unwrap()
    }

    fn part(key: &str, name: &str) -> Item {
        Item { key: key.into(), name: name.into(), pack: 1.0, category: "Things".into(), price: Some(0.1), ..Default::default() }
    }

    /// Two boxes with a lid and four screws each go into a crate.
    pub(super) fn plan() -> Snapshot {
        let made = |key: &str, name: &str| Item { made: true, price: None, ..part(key, name) };
        let line = |parent: &str, child: &str, qty: f64| Line { parent: parent.into(), child: child.into(), qty };
        let order = |key: &str, qty: f64, parts: &[(&str, f64)]| Order {
            key: key.into(),
            item: Some(key.into()),
            qty,
            name: format!("Make {key}"),
            stage: "Work".into(),
            parts: parts.iter().map(|(k, q)| (k.to_string(), *q)).collect(),
            steps: vec!["Do it".into()],
            ..Default::default()
        };
        Snapshot {
            name: "Crate".into(),
            root: "crate".into(),
            commit: "one".into(),
            stages: vec!["Work".into()],
            items: vec![part("screw", "Screw"), part("lid", "Lid"), part("glue", "Glue"), made("box", "Box"), made("crate", "Crate")],
            lines: vec![line("box", "screw", 4.1), line("box", "lid", 1.0), line("box", "glue", 0.1), line("crate", "box", 2.0)],
            orders: vec![order("box", 2.0, &[("screw", 8.2), ("lid", 2.0), ("glue", 0.2)]), order("crate", 1.0, &[("box", 2.0)])],
            ..Default::default()
        }
    }

    /// As JobView 0.2.0 left it, after a script changed the tables and not the text of the plan.
    fn old(file: &Path, plan: &Snapshot) -> Connection {
        let db = Connection::open(file).unwrap();
        for step in &MIGRATIONS[..2] {
            db.execute_batch(step).unwrap();
        }
        db.pragma_update(None, "user_version", 2).unwrap();
        db.execute("INSERT INTO plan VALUES (1, ?1)", [encode(plan)]).unwrap();
        for (n, i) in plan.items.iter().enumerate() {
            db.execute("INSERT INTO item VALUES (?1, ?2, ?3)", params![i.key, n as i64, encode(i)]).unwrap();
        }
        for l in &plan.lines {
            db.execute("INSERT INTO line VALUES (?1, ?2, ?3)", params![l.parent, l.child, l.qty]).unwrap();
        }
        for (n, o) in plan.orders.iter().enumerate() {
            db.execute("INSERT INTO works_order VALUES (?1, ?2, 1, ?3)", params![o.key, n as i64, encode(o)]).unwrap();
            db.execute("INSERT INTO order_number (key) VALUES (?1)", [&o.key]).unwrap();
        }
        db
    }

    pub(crate) fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jobview-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_changed_list_survives_the_migration_and_two_restarts() {
        let dir = folder("changed");
        let file = dir.join("jobview.db");
        // The real plan, with a part replaced, one changed, one added and an order added, all behind the app's back.
        let plan = crate::project().unwrap();
        let db = old(&file, &plan);
        let gone = plan.lines.iter().find(|l| plan.items.iter().any(|i| i.key == l.child && !i.made)).unwrap().child.clone();
        db.execute("DELETE FROM item WHERE key = ?1", [&gone]).unwrap();
        db.execute("INSERT INTO item VALUES ('own', 7, ?1)", [" {\"key\": \"own\", \"name\":\"My own part\", \"pack\": 3, \"price\": 0.30000000000000004}"]).unwrap();
        db.execute("UPDATE line SET child = 'own', qty = 1.0/3 WHERE child = ?1", [&gone]).unwrap();
        db.execute("UPDATE item SET data = json_set(data, '$.note', 'Mine') WHERE key = 'mouse'", []).unwrap();
        db.execute("UPDATE works_order SET data = replace(data, ?1, 'own')", [format!("\"{gone}\"")]).unwrap();
        db.execute("INSERT INTO works_order VALUES ('mine', 999, 1, ?1)", [r#"{"key":"mine","name":"My own order","stage":"Work","qty":1.0,"steps":["Do it"]}"#]).unwrap();
        db.execute_batch(
            "INSERT INTO order_state VALUES ('ask-cdu', 'done', '2026-12-01', '2026-12-02', 'They said yes'), ('frame', 'open', NULL, NULL, 'A note');
             INSERT INTO step_done VALUES ('ask-cdu', 'Ask');
             INSERT INTO price VALUES ('mouse', 25.1, 'Shop', '', '2026-12-01');
             INSERT INTO purchase VALUES (3, 'gpu', 1, 899.99, 'Shop', '2026-12-01', NULL), (9, 'own', 3, NULL, '', '2026-12-02', '2026-12-03');
             INSERT INTO setting VALUES ('folder', '/nowhere');
             INSERT INTO model VALUES (4, 'mouse', 'mouse.stl', 'stl', '2026-12-01');",
        )
        .unwrap();
        let before = EVERY.map(|t| dump(&db, t));
        let setting = dump(&db, "setting");
        assert!(before.iter().all(|t| !t.is_empty()));
        drop(db);

        for _ in 0..3 {
            let mut s = Store::open(&file).unwrap();
            assert!(!s.load(&plan).unwrap());
            for (table, before) in EVERY.iter().zip(&before) {
                let now = dump(s.db(), table);
                // The order without a number gets one. Nothing else may change.
                let more = usize::from(*table == "order_number");
                assert_eq!((now.len(), &now[..before.len()]), (before.len() + more, &before[..]), "{table}");
            }
            assert_eq!(dump(s.db(), "setting"), setting);
            let state = s.state().unwrap();
            let mouse = &state.items.iter().find(|i| i.item.key == "mouse").unwrap().item;
            assert_eq!((mouse.price, mouse.supplier.as_str(), mouse.url.as_str(), mouse.price_date.as_str()), (Some(25.1), "Shop", "", "2026-12-01"));
            assert!(state.offer.is_none(), "the built-in plan is the one it came from");
            assert!(state.items.iter().any(|i| i.item.key == "own") && !state.items.iter().any(|i| i.item.key == gone));
            assert!(state.lines.iter().any(|l| l.child == "own") && !state.lines.iter().any(|l| l.child == gone));
            assert!(state.orders.iter().any(|o| o.order.key == "mine"));
            assert!(export(&state, "bom").unwrap().contains("My own part") && export(&state, "buying").unwrap().contains("My own part"));
            assert_eq!((state.name.as_str(), state.root.as_str(), state.stages.len()), (plan.name.as_str(), plan.root.as_str(), plan.stages.len()));
            assert!(!is_untouched(s.db()).unwrap());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_migration_finds_the_plan_as_it_was() {
        let dir = folder("base");
        let file = dir.join("jobview.db");
        let plan = crate::project().unwrap();
        // An early version wrote fewer fields.
        old(&file, &plan).execute("UPDATE plan SET text = json_remove(text, '$.tracker')", []).unwrap();
        let mut s = Store::open(&file).unwrap();
        s.load(&plan).unwrap();
        assert_eq!(s.state().unwrap().tracker, "");
        let (base, new) = (read_base(s.db()).unwrap(), rows_of(&plan));
        assert_eq!(base.len(), new.len());
        assert!(new.keys().filter(|k| k.0 != "project").all(|k| same(k, base.get(k), new.get(k))));
        assert!(is_untouched(s.db()).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    pub(super) fn store(plan: &Snapshot) -> Store {
        let mut s = Store::in_memory().unwrap();
        s.load(plan).unwrap();
        s
    }

    /// As the change of the user would, until there is one for it.
    fn edit(s: &mut Store, what: &str, text: &str) {
        let tx = s.db.transaction().unwrap();
        let before = all_rows(&tx).unwrap();
        tx.execute_batch(text).unwrap();
        note(&tx, By::App, what, &before).unwrap();
        tx.commit().unwrap();
    }

    fn price(s: &State, key: &str) -> Option<f64> {
        s.items.iter().find(|i| i.item.key == key).unwrap().item.price
    }

    fn list(s: &Store) -> [Vec<String>; 3] {
        ["item", "line", "works_order"].map(|t| {
            let mut all = dump(s.db(), t);
            all.sort();
            all
        })
    }

    #[test]
    fn a_new_built_in_plan_asks_and_the_users_changes_win() {
        let mut s = store(&plan());
        edit(&mut s, "Mine", "UPDATE item SET data = json_set(data, '$.price', 7.5) WHERE key = 'lid'");
        let before = list(&s);
        let mut new = plan();
        new.commit = "two".into();
        new.items[0].price = Some(0.2);
        new.items[1].price = Some(9.0);
        new.items.insert(0, part("handle", "Handle"));
        new.lines.push(Line { parent: "crate".into(), child: "handle".into(), qty: 1.0 });
        new.orders[1].parts.insert("handle".into(), 1.0);

        for _ in 0..2 {
            assert!(!s.load(&new).unwrap());
            assert_eq!(list(&s), before, "nothing changes without an answer");
        }
        let offer = s.state().unwrap().offer.unwrap();
        assert!(!offer.refused);
        let find = |name: &str| offer.differs.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no {name}"));
        assert_eq!((find("Handle").how, find("Handle in Crate").how, find("Make crate").how), (How::Added, How::Added, How::Changed));
        assert_eq!((find("Screw").detail.as_str(), find("Screw").kept), ("price: 0.1 → 0.2", false));
        assert_eq!((find("Lid").detail.as_str(), find("Lid").kept), ("price: 0.1 → 9", true));

        let now = s.change(Change::Plan { take: false }).unwrap();
        assert!(now.offer.unwrap().refused);
        assert_eq!(list(&s), before);
        s.load(&new).unwrap();
        assert!(s.state().unwrap().offer.unwrap().refused, "it isn't asked again");

        let now = s.change(Change::Plan { take: true }).unwrap();
        assert_eq!((price(&now, "lid"), price(&now, "screw"), price(&now, "handle")), (Some(7.5), Some(0.2), Some(0.1)));
        assert_eq!((now.commit.as_str(), now.offer.is_none(), now.problems.len()), ("two", true, 0));
        assert_eq!(now.items[0].item.key, "handle", "in the order of the plan");
        assert!(s.change(Change::Plan { take: true }).is_err());
        let entry = &s.history().unwrap()[0];
        assert_eq!((entry.by.as_str(), entry.what.as_str()), ("update", "Took on the new built-in plan, two"));

        // Undone, the older plan is the base again, and it isn't asked at once.
        let id = entry.id;
        let now = s.change(Change::Restore { before: id }).unwrap();
        assert_eq!((now.commit.as_str(), price(&now, "screw"), now.items.len()), ("one", Some(0.1), 5));
        assert!(now.offer.unwrap().refused);
    }

    #[test]
    fn a_backup_comes_before_a_new_plan_and_before_going_back() {
        let dir = folder("aside");
        let mut s = Store::open(&dir.join("jobview.db")).unwrap();
        s.load(&plan()).unwrap();
        let mut new = plan();
        new.items[0].price = Some(0.2);
        s.load(&new).unwrap();
        assert!(!dir.join("backups").exists());
        let copies = || std::fs::read_dir(dir.join("backups")).unwrap().flatten().map(|f| f.path()).collect::<Vec<_>>();
        s.change(Change::Plan { take: true }).unwrap();
        let made = copies();
        assert_eq!(made.len(), 1);
        assert_eq!(price(&Store::open(&made[0]).unwrap().state().unwrap(), "screw"), Some(0.1), "from before it");
        let id = s.history().unwrap()[0].id;
        s.change(Change::Restore { before: id }).unwrap();
        assert_eq!(copies().iter().filter(|f| f.extension().is_some_and(|e| e == "db")).count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_belongs_together_is_taken_or_kept_together() {
        let mut s = store(&plan());
        // The user uses five screws a box. The plan now wants six, and no lid.
        edit(&mut s, "Five", "UPDATE line SET qty = 5 WHERE child = 'screw'; UPDATE works_order SET data = replace(data, '8.2', '10.0') WHERE key = 'box';");
        let mut new = plan();
        new.items.retain(|i| i.key != "lid");
        new.lines.retain(|l| l.child != "lid");
        new.lines[0].qty = 6.0;
        new.orders[0].parts.shift_remove("lid");
        new.orders[0].parts.insert("screw".into(), 12.0);
        s.load(&new).unwrap();
        let now = s.change(Change::Plan { take: true }).unwrap();
        let order = &now.orders.iter().find(|o| o.order.key == "box").unwrap().order;
        assert_eq!((order.parts["screw"], order.parts["lid"]), (10.0, 2.0));
        assert_eq!(now.lines.iter().filter(|l| l.parent == "box").map(|l| l.qty).collect::<Vec<_>>(), [5.0, 1.0, 0.1]);
        assert!(now.problems.is_empty(), "the lid stays, since the user's box has one: {:?}", now.problems);
    }

    #[test]
    fn a_plan_brings_back_what_it_needs() {
        let mut s = store(&plan());
        edit(
            &mut s,
            "No glue",
            "DELETE FROM item WHERE key = 'glue'; DELETE FROM line WHERE child = 'glue'; UPDATE works_order SET data = json_remove(data, '$.parts.glue') WHERE key = 'box';",
        );
        assert!(s.state().unwrap().problems.is_empty());
        let mut new = plan();
        new.lines.push(Line { parent: "crate".into(), child: "glue".into(), qty: 1.0 });
        new.orders[1].parts.insert("glue".into(), 1.0);
        s.load(&new).unwrap();
        let now = s.change(Change::Plan { take: true }).unwrap();
        assert!(now.problems.is_empty(), "{:?}", now.problems);
        assert_eq!(now.lines.iter().filter(|l| l.child == "glue").map(|l| l.parent.as_str()).collect::<Vec<_>>(), ["crate"]);
    }

    #[test]
    fn going_back_undoes_the_list_and_nothing_else() {
        let mut s = store(&plan());
        let first = list(&s);
        edit(&mut s, "A dearer lid", "UPDATE item SET data = json_set(data, '$.price', 7.5) WHERE key = 'lid'");
        let second = list(&s);
        s.by = By::Mcp;
        let bought =
            |key: &str| Change::Buy { lines: vec![Bought { item: key.into(), packs: 9.0, paid: Some(1.0), supplier: String::new() }], date: "2026-12-23".into(), arrived: true };
        for key in ["screw", "lid", "glue"] {
            s.change(bought(key)).unwrap();
        }
        s.change(Change::Note { order: "crate".into(), text: "Mind the paint".into() }).unwrap();
        s.change(Change::Start { order: "box".into() }).unwrap();
        s.change(Change::Step { order: "box".into(), step: "Do it".into(), done: true }).unwrap();
        s.change(Change::Step { order: "box".into(), step: "Do it".into(), done: true }).unwrap();
        edit(
            &mut s,
            "A string",
            "INSERT INTO item SELECT 'string', 9, replace(replace(data, 'glue', 'string'), 'Glue', 'String') FROM item WHERE key = 'glue';
             INSERT INTO line VALUES ('crate', 'string', 0.3); DELETE FROM line WHERE child = 'lid';
             UPDATE works_order SET data = json_set(data, '$.note', 'Mine') WHERE key = 'box';",
        );
        s.change(bought("string")).unwrap();

        let history = s.history().unwrap();
        let told: Vec<_> = history.iter().rev().map(|e| (e.by.as_str(), e.what.as_str(), e.differs.len())).collect();
        assert_eq!(
            told,
            [
                ("app", "A dearer lid", 1),
                ("mcp", "Bought Screw", 0),
                ("mcp", "Bought Lid", 0),
                ("mcp", "Bought Glue", 0),
                ("mcp", "Changed the notes of WO-002 Make crate", 0),
                ("mcp", "Started WO-001 Make box", 0),
                ("mcp", "Ticked “Do it” of WO-001 Make box", 0),
                ("app", "A string", 4),
                ("mcp", "Bought String", 0),
            ],
            "what changes nothing isn't told"
        );
        assert!(!history[0].at.is_empty());

        let done = DONE.iter().map(|t| dump(s.db(), t.name)).collect::<Vec<_>>();
        let string = history.iter().find(|e| e.what == "A string").unwrap().id;
        let now = s.change(Change::Restore { before: string }).unwrap();
        assert_eq!(DONE.iter().map(|t| dump(s.db(), t.name)).collect::<Vec<_>>(), done, "purchases, progress and notes stay");
        assert!(now.items.iter().find(|i| i.item.key == "string").unwrap().dropped, "it was bought, so it is still there");
        assert_eq!(now.lines.len(), 4);
        // An order that was begun goes on as it is now.
        assert_eq!(now.orders.iter().find(|o| o.order.key == "box").unwrap().order.note, "Mine");
        assert_eq!(list(&s)[1], second[1]);
        s.change(Change::Unbuy { id: now.purchases.iter().find(|p| p.item == "string").unwrap().id }).unwrap();

        let entry = s.history().unwrap().into_iter().find(|e| e.by == "restore").unwrap();
        assert!(entry.what.starts_with("Took the list back to before ") && entry.what.ends_with(": A string"), "{}", entry.what);
        // Going back is a change too, which can be undone.
        let now = s.change(Change::Restore { before: entry.id }).unwrap();
        assert!(now.lines.iter().any(|l| l.child == "string" && l.qty == 0.3) && !now.items.iter().find(|i| i.item.key == "string").unwrap().dropped);
        let now = s.change(Change::Restore { before: history.last().unwrap().id }).unwrap();
        assert_eq!(price(&now, "lid"), Some(0.1));
        assert_eq!(list(&s)[1], first[1]);
        assert!(s.change(Change::Restore { before: 9999 }).unwrap_err().contains("no such entry"));
        let last = s.history().unwrap()[0].id;
        s.change(Change::Note { order: "crate".into(), text: String::new() }).unwrap();
        assert!(s.change(Change::Restore { before: last + 1 }).unwrap_err().contains("already"));
    }

    fn problems(change: &str) -> (State, Vec<String>) {
        let mut s = store(&plan());
        edit(&mut s, "Broken", change);
        let state = s.state().unwrap();
        for what in ["buying", "bom", "orders"] {
            export(&state, what).unwrap();
        }
        let texts = state.problems.iter().map(|p| p.text.clone()).collect();
        (state, texts)
    }

    #[test]
    fn a_line_to_a_missing_part_is_named_and_the_rest_works() {
        assert!(store(&plan()).state().unwrap().problems.is_empty());
        let (state, texts) = problems("DELETE FROM item WHERE key = 'lid'");
        assert_eq!(texts, ["Box contains `lid`, which isn't in the parts list.", "WO-001 Make box needs `lid`, which isn't in the parts list."]);
        assert_eq!((state.items.len(), state.lines.len(), state.orders.len()), (4, 4, 2));
        assert_eq!(state.items.iter().find(|i| i.item.key == "crate").unwrap().cost.unpriced, 1, "its cost isn't complete");
        assert!(state.orders[0].waits.contains(&Wait::Missing { key: "lid".into() }));
        assert!(export(&state, "bom").unwrap().contains("lid (not in the parts list)"));
        let (_, texts) = problems("DELETE FROM item WHERE key = 'crate'");
        assert!(texts.iter().any(|t| t.starts_with("The whole build")) && texts.iter().any(|t| t == "Box goes into `crate`, which isn't in the parts list."), "{texts:?}");
        let (state, texts) = problems("UPDATE item SET data = 'nonsense' WHERE key = 'lid'");
        assert!(texts[0].starts_with("The part `lid` can't be read") && state.items.len() == 4, "{texts:?}");
    }

    #[test]
    fn a_circle_is_named_and_has_an_end() {
        let (state, texts) = problems("INSERT INTO line VALUES ('box', 'crate', 1)");
        assert_eq!(texts.len(), 1);
        assert!(texts[0].contains("is part of itself: Box ▸ Crate ▸ Box"), "{texts:?}");
        assert_eq!(state.lines.len(), 4);
        let (_, texts) = problems("UPDATE works_order SET data = json_set(data, '$.after', json('[\"crate\"]')) WHERE key = 'box'");
        assert_eq!(texts, ["These works orders wait for each other, so none can start: WO-001 Make box ▸ WO-002 Make crate ▸ WO-001 Make box."]);
        let (_, texts) = problems("UPDATE works_order SET data = json_set(data, '$.after', json('[\"paint\"]')) WHERE key = 'box'");
        assert_eq!(texts, ["WO-001 Make box waits for the works order `paint`, which isn't there."]);
        let (_, texts) = problems("UPDATE works_order SET data = json_set(data, '$.qty', 1.0) WHERE key = 'box'");
        assert_eq!(texts, ["WO-002 Make crate can never start: it needs 2 of Box, but the works orders leave 1."]);
    }

    #[test]
    fn a_missing_model_file_is_named() {
        let dir = folder("models");
        let mut s = Store::open(&dir.join("jobview.db")).unwrap();
        s.load(&plan()).unwrap();
        s.db.execute("INSERT INTO model VALUES (1, 'lid', 'lid.stl', 'stl', '2026-12-23')", []).unwrap();
        let now = s.state().unwrap();
        assert_eq!(now.problems.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["The model file lid.stl of Lid isn't there."]);
        assert_eq!(now.problems[0].item.as_deref(), Some("lid"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_total_says_whether_it_is_complete() {
        let mut s = store(&plan());
        let money = s.state().unwrap().money;
        assert!(money.to_spend_complete && money.spent_complete);
        let now = s.change(Change::Price { item: "lid".into(), price: None, supplier: String::new(), url: String::new() }).unwrap();
        assert!(!now.money.to_spend_complete && now.money.unpriced == 1);
        let lines = vec![Bought { item: "lid".into(), packs: 2.0, paid: None, supplier: String::new() }];
        let now = s.change(Change::Buy { lines, date: "2026-12-23".into(), arrived: false }).unwrap();
        assert!(now.money.to_spend_complete && !now.money.spent_complete);
    }
}

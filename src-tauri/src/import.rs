//! Moves what JobView kept in a database, up to version 0.3, into a project folder. Once: this is all that is left of
//! the database.
//!
//! The old file is only read, into a copy in memory. What was written is read back and compared with it, and if
//! anything differs the new folder is emptied again.

use crate::project::{About, DesignFile, ModelFile, Order, POUNDS, Part, Progress, Project, Purchase, Search, Source, Step, is_key, order_key, version};
use crate::project::{State, Status};
use crate::store::Store;
use indexmap::IndexMap;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;
type Quantities = IndexMap<String, f64>;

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
    SOURCES,
];

/// `price` had room for one shop a part, in pounds. Each of its rows becomes the part's only source.
const SOURCES: &str = "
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

/// What came over, and what there was no place for.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub parts: usize,
    pub orders: usize,
    pub purchases: usize,
    pub models: usize,
    /// Of parts and works orders that the list no longer had. It is still in the old database.
    pub left_out: Vec<String>,
}

// The list as the old database has it: each part and works order is a JSON text there.

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Snapshot {
    name: String,
    root: String,
    /// Where an issue's page is, but for its number.
    tracker: String,
    stages: Vec<String>,
    items: Vec<Item>,
    lines: Vec<Line>,
    orders: Vec<OldOrder>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Item {
    key: String,
    name: String,
    made: bool,
    /// A trial piece: made and tested, but not part of the finished thing.
    trial: bool,
    /// One is enough for every order, like a roll of tape.
    shared: bool,
    category: String,
    mpn: String,
    unit: String,
    /// How many come together. The price is for one pack.
    pack: f64,
    price: Option<f64>,
    price_date: String,
    supplier: String,
    url: String,
    note: String,
    issue: Option<u32>,
    /// The order that must be finished before this is bought.
    gate: Option<String>,
    /// What it looks like. The best one is first.
    models: Vec<Model>,
    /// The user no longer needs it, or has another in its place. A plan never says so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    retired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    replaced_by: Option<String>,
}

/// A STEP, STL, OBJ or 3MF file of the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    file: String,
    /// Which parts of the file it is: those with this name, or whose name starts with it. Empty for all.
    #[serde(default)]
    parts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Line {
    parent: String,
    child: String,
    qty: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct OldOrder {
    key: String,
    /// What it makes. A check or a decision makes nothing.
    item: Option<String>,
    qty: f64,
    name: String,
    stage: String,
    issue: Option<u32>,
    hold: String,
    note: String,
    source: String,
    after: Vec<String>,
    /// Used up by the order.
    parts: Quantities,
    /// Must be there, but isn't used up.
    needs: Quantities,
    steps: Vec<String>,
}

/// A works order as the user left it.
#[derive(Default)]
struct Stand {
    number: i64,
    status: Option<Progress>,
    started_on: Option<String>,
    done_on: Option<String>,
    notes: String,
    ticks: HashSet<String>,
}

/// Everything in the old database.
#[derive(Default)]
struct Old {
    plan: Snapshot,
    /// Parts that were only kept because they were bought or had a model.
    dropped: HashSet<String>,
    stands: HashMap<String, Stand>,
    last_order: i64,
    /// Of the parts whose sources the user changed.
    sources: HashMap<String, Vec<Source>>,
    searched: HashMap<String, Search>,
    purchases: Vec<Purchase>,
    /// Part, name, and where the copy is.
    models: Vec<(String, String, PathBuf)>,
    /// Orders that were started and then left the plan.
    gone: HashSet<String>,
    left_out: Vec<String>,
}

fn sql(e: rusqlite::Error) -> String {
    format!("The old database: {e}")
}

fn rows<T>(db: &Connection, query: &str, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> Res<Vec<T>> {
    let mut statement = db.prepare(query).map_err(sql)?;
    statement.query_map([], f).map_err(sql)?.collect::<Result<_, _>>().map_err(sql)
}

fn json<T: serde::de::DeserializeOwned>(what: &str, text: &str) -> Res<T> {
    serde_json::from_str(text).map_err(|e| format!("The old database: {what} can't be read. {e}"))
}

/// Copies the database into memory, and brings the copy up to the last version.
fn copy_of(file: &Path) -> Res<Connection> {
    let from = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(sql)?;
    let mut db = Connection::open_in_memory().map_err(sql)?;
    rusqlite::backup::Backup::new(&from, &mut db).and_then(|b| b.run_to_completion(1000, std::time::Duration::from_millis(5), None)).map_err(sql)?;
    let version: usize = db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).map_err(sql)?.try_into().unwrap_or(usize::MAX);
    if version == 0 || version > MIGRATIONS.len() {
        return Err("That isn't a database of JobView 0.3 or older.".into());
    }
    for step in &MIGRATIONS[version..] {
        db.execute_batch(step).map_err(sql)?;
    }
    Ok(db)
}

impl Old {
    fn read(file: &Path) -> Res<Self> {
        #[derive(Deserialize)]
        #[serde(default)]
        #[derive(Default)]
        struct Facts {
            name: String,
            root: String,
            tracker: String,
            stages: Vec<String>,
        }
        let db = copy_of(file)?;
        let mut old = Self::default();
        let facts: Option<String> = db.query_row("SELECT data FROM project", [], |r| r.get(0)).optional().map_err(sql)?;
        let facts: Facts = json("the project", &facts.ok_or("There is no parts list in the old database.")?)?;
        old.plan = Snapshot { name: facts.name, root: facts.root, tracker: facts.tracker, stages: facts.stages, ..Default::default() };
        for (key, data, seq) in rows(&db, "SELECT key, data, seq FROM item ORDER BY seq < 0, seq", |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let item: Item = json(&format!("the part `{key}`"), &data)?;
            if seq < 0 {
                old.dropped.insert(key.clone());
            }
            old.plan.items.push(Item { key, ..item });
        }
        old.plan.lines = rows(&db, "SELECT parent, child, qty FROM line ORDER BY rowid", |r| Ok(Line { parent: r.get(0)?, child: r.get(1)?, qty: r.get(2)? }))?;
        let mut ticks: HashMap<String, HashSet<String>> = HashMap::new();
        for (key, step) in rows(&db, "SELECT key, step FROM step_done", |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
            ticks.entry(key).or_default().insert(step);
        }
        let orders = "SELECT n.key, o.data, coalesce(o.current, 1), n.number, coalesce(s.status, 'open'), s.started_on, s.done_on, coalesce(s.note, '')
                      FROM order_number n LEFT JOIN works_order o USING (key) LEFT JOIN order_state s USING (key) ORDER BY n.number";
        type Row = (String, Option<String>, bool, i64, String, Option<String>, Option<String>, String);
        let all: Vec<Row> = rows(&db, orders, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?;
        for (key, data, current, number, status, started_on, done_on, notes) in all {
            old.last_order = old.last_order.max(number);
            let Some(data) = data else {
                if !notes.trim().is_empty() {
                    old.left_out.push(format!("The notes on {}, which was taken off the list.", order_key(number)));
                }
                continue;
            };
            let order: OldOrder = json(&order_key(number), &data)?;
            let status = match status.as_str() {
                "done" => Some(Progress::Done),
                "started" => Some(Progress::Started),
                _ => None,
            };
            if !current {
                old.gone.insert(key.clone());
            }
            let ticks = ticks.remove(&key).unwrap_or_default();
            old.stands.insert(key.clone(), Stand { number, status, started_on, done_on, notes, ticks });
            old.plan.orders.push(OldOrder { key, ..order });
        }
        // A number that was given and then lost its order is never used again either.
        let last: Option<i64> = db.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'order_number'", [], |r| r.get(0)).optional().map_err(sql)?;
        old.last_order = old.last_order.max(last.unwrap_or(0));
        for item in rows(&db, "SELECT item FROM sourced", |r| r.get::<_, String>(0))? {
            old.sources.insert(item, vec![]);
        }
        let sources = rows(&db, "SELECT item, shop, url, price, currency, checked_on FROM source ORDER BY place, id", |r| {
            Ok((r.get::<_, String>(0)?, Source { id: 0, shop: r.get(1)?, url: r.get(2)?, price: r.get(3)?, currency: r.get(4)?, checked_on: r.get(5)? }))
        })?;
        for (item, source) in sources {
            old.sources.entry(item).or_default().push(source);
        }
        old.searched = rows(&db, "SELECT item, note, searched_on FROM searched", |r| Ok((r.get(0)?, Search { note: r.get(1)?, on: r.get(2)? })))?.into_iter().collect();
        old.purchases = rows(&db, "SELECT item, qty, paid, supplier, ordered_on, arrived_on FROM purchase ORDER BY ordered_on, id", |r| {
            Ok(Purchase { id: 0, part: r.get(0)?, quantity: r.get(1)?, paid: r.get(2)?, shop: r.get(3)?, ordered_on: r.get(4)?, arrived_on: r.get(5)? })
        })?;
        let known: HashSet<String> = old.plan.items.iter().map(|i| i.key.clone()).collect();
        for (id, item, name, extension) in rows(&db, "SELECT id, item, name, extension FROM model ORDER BY id DESC", |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
        })? {
            let path = file.with_extension("models").join(format!("{id}.{extension}"));
            if !known.contains(&item) {
                old.left_out.push(format!("The model file {name}: its part isn't on the list."));
            } else if path.is_file() {
                old.models.push((item, name, path));
            } else {
                old.left_out.push(format!("The model file {name}: JobView's copy of it isn't there."));
            }
        }
        let mut of_none: Vec<_> = old.sources.keys().chain(old.searched.keys()).filter(|k| !known.contains(*k)).cloned().collect();
        of_none.sort();
        of_none.dedup();
        old.left_out.extend(of_none.iter().map(|k| format!("Where `{k}` can be bought: that part isn't on the list.")));
        Ok(old)
    }

    /// The sources that were shown: the user's own, or else the one that came with the list.
    fn sources_of(&self, i: &Item) -> Vec<Source> {
        if i.made {
            return vec![];
        }
        self.sources.get(&i.key).cloned().unwrap_or_else(|| {
            let listed = Source { id: 0, shop: i.supplier.clone(), url: i.url.clone(), price: i.price, currency: POUNDS.into(), checked_on: i.price_date.clone() };
            if listed.shop.is_empty() && listed.url.is_empty() && listed.price.is_none() { vec![] } else { vec![listed] }
        })
    }

    fn searched_of(&self, i: &Item) -> Option<Search> {
        let found = self.sources_of(i).iter().any(|s| !s.shop.is_empty() || !s.url.is_empty());
        self.searched.get(&i.key).filter(|_| !i.made && !found).cloned()
    }

    fn is_retired(&self, i: &Item) -> bool {
        i.retired || self.dropped.contains(&i.key)
    }

    fn number(&self, order: &str) -> Res<String> {
        self.stands
            .get(order)
            .map(|s| order_key(s.number))
            .ok_or_else(|| format!("Something waits for the works order `{order}`, which isn't there. Correct that in the old JobView first."))
    }

    fn project(&self) -> Res<Project> {
        let keys = new_keys(
            self.plan.items.iter().map(|i| &i.key).chain(self.purchases.iter().map(|p| &p.part)).chain(self.plan.orders.iter().flat_map(|o| o.parts.keys().chain(o.needs.keys()))),
        );
        let key = |old: &String| keys[old].clone();
        let mut p = Project {
            about: About {
                name: self.plan.name.clone(),
                root: keys.get(&self.plan.root).cloned().unwrap_or(self.plan.root.clone()),
                stages: self.plan.stages.clone(),
                last_order: self.last_order,
                ..Default::default()
            },
            ..Default::default()
        };
        for i in &self.plan.items {
            p.parts.push(Part {
                key: key(&i.key),
                name: i.name.clone(),
                made: i.made,
                trial: i.trial,
                shared: i.shared,
                material: String::new(),
                bare_board: false,
                fits: vec![],
                category: i.category.clone(),
                mpn: i.mpn.clone(),
                unit: i.unit.clone(),
                pack: if i.pack > 0.0 { i.pack } else { 1.0 },
                do_not_order_before: i.gate.as_ref().map(|g| self.number(g)).transpose()?,
                retired: self.is_retired(i),
                replaced_by: i.replaced_by.as_ref().map(|k| keys.get(k).unwrap_or(k).clone()),
                comments: comments(&[&i.note], i.issue, &self.plan.tracker),
                searched: self.searched_of(i),
                sources: self.sources_of(i),
                design_files: i.models.iter().map(|m| DesignFile { file: m.file.clone(), parts: m.parts.clone() }).collect(),
            });
        }
        for o in &self.plan.orders {
            let s = &self.stands[&o.key];
            let quantities = |of: &Quantities| of.iter().map(|(k, q)| (key(k), *q)).collect();
            p.orders.push(Order {
                key: order_key(s.number),
                name: o.name.clone(),
                stage: o.stage.clone(),
                kind: None,
                makes: o.item.as_ref().map(|k| keys.get(k).unwrap_or(k).clone()),
                quantity: if o.qty > 0.0 { o.qty } else { 1.0 },
                file: o.source.clone(),
                hold: o.hold.clone(),
                after: o.after.iter().map(|a| self.number(a)).collect::<Res<_>>()?,
                status: s.status,
                started_on: s.started_on.clone(),
                done_on: s.done_on.clone(),
                // What the design says about it was shown at the top.
                comments: comments(&[&o.note, &s.notes], o.issue, &self.plan.tracker),
                parts: quantities(&o.parts),
                needs: quantities(&o.needs),
                steps: o.steps.iter().map(|text| Step { text: text.clone(), done: s.ticks.contains(text) }).collect(),
            });
        }
        p.orders.sort_by_key(|o| crate::project::number_of(&o.key));
        p.purchases = self.purchases.iter().map(|b| Purchase { part: key(&b.part), ..b.clone() }).collect();
        for (item, name, path) in &self.models {
            let files = p.models.entry(key(item)).or_default();
            let meta = std::fs::metadata(path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
            files.push(ModelFile { name: free(name, files), path: path.clone(), version: version(&meta) });
        }
        Ok(p)
    }
}

/// Two files of one part can have had the same name.
fn free(name: &str, files: &[ModelFile]) -> String {
    let name = name.trim_start_matches('.').replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), "-");
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    let taken = |n: &String| files.iter().any(|f| f.name.to_lowercase() == n.to_lowercase());
    (1..).map(|n| if n == 1 { name.clone() } else { format!("{stem} ({n}).{extension}") }).find(|n| !taken(n)).expect("there is always another number")
}

/// A part's key names a folder now, so some signs can't be in it, and Lid and lid can't be two parts.
fn new_keys<'a>(old: impl Iterator<Item = &'a String>) -> HashMap<String, String> {
    let mut keys: HashMap<String, String> = HashMap::new();
    let mut taken = HashSet::new();
    for k in old {
        if keys.contains_key(k) {
            continue;
        }
        let plain: String = k.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(90).collect();
        let plain = Some(plain.trim_matches([' ', '.']).to_string()).filter(|k| is_key(k)).unwrap_or("part".into());
        let free = (1..).map(|n| if n == 1 { plain.clone() } else { format!("{plain} {n}") }).find(|k| !taken.contains(&k.to_lowercase())).expect("there is always another number");
        taken.insert(free.to_lowercase());
        keys.insert(k.clone(), free);
    }
    keys
}

// ------------------------------------------------------------------ notes to comments

/// The notes one under the other, and a link to the issue at the end.
fn comments(notes: &[&String], issue: Option<u32>, tracker: &str) -> String {
    let link = issue.map(|n| if tracker.starts_with("https://") { format!("[#{n}]({tracker}{n})") } else { format!("Issue #{n}") });
    let all = notes.iter().map(|n| as_markdown(n)).chain(link).filter(|t| !t.is_empty());
    all.collect::<Vec<_>>().join("\n\n")
}

/// Plain text so that it looks the same as Markdown, in which a line break is a line break.
pub fn as_markdown(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim_matches('\n').trim_end().split('\n') {
        let line = line.trim_end().replace('\t', "    ");
        if line.is_empty() {
            // One empty line is a gap between paragraphs. More of them would be one gap too.
            lines.push(if lines.last().is_some_and(|l| l.is_empty() || l.ends_with('\n')) { "&nbsp;\n".into() } else { String::new() });
            continue;
        }
        let body = line.trim_start_matches(' ');
        let mut out = "&nbsp;".repeat(line.len() - body.len());
        let chars: Vec<char> = body.chars().collect();
        // At the start of a line these make a heading, a quote, a list, a line or a table.
        let digits = chars.iter().take_while(|c| c.is_ascii_digit()).count();
        let at_start = if out.is_empty() && digits > 0 && matches!(chars.get(digits), Some('.' | ')')) && chars.get(digits + 1).is_none_or(|c| *c == ' ') { digits } else { 0 };
        for (n, c) in chars.iter().enumerate() {
            let near = |by: isize| n.checked_add_signed(by).and_then(|n| chars.get(n)).copied().unwrap_or(' ');
            let escape = match c {
                '\\' | '`' | '*' | '[' => true,
                '_' => !(near(-1).is_alphanumeric() && near(1).is_alphanumeric()),
                '~' => near(-1) == '~' || near(1) == '~',
                '<' => near(1).is_alphabetic() || matches!(near(1), '/' | '!' | '?'),
                '&' => chars[n + 1..].iter().find(|c| !(c.is_alphanumeric() || **c == '#')) == Some(&';'),
                '#' | '>' | '+' | '-' | '=' | ':' | '|' => n == 0,
                '.' | ')' => n > 0 && n == at_start,
                _ => false,
            };
            if escape {
                out.push('\\');
            }
            // Spaces next to each other would become one.
            if *c == ' ' && near(1) == ' ' { out += "&nbsp;" } else { out.push(*c) }
        }
        lines.push(out);
    }
    lines.join("\n")
}

/// The text that such Markdown shows. Written apart from the above, to check it.
fn shown(markdown: &str) -> String {
    let mut out = String::new();
    let mut rest = markdown.replace("&nbsp;", " ");
    while let Some(at) = rest.find('\\') {
        out += &rest[..at];
        out.extend(rest[at + 1..].chars().next());
        rest = rest[at + 1..].chars().skip(1).collect();
    }
    out + &rest
}

/// Without what can't be seen.
fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------------ all of it

/// Where an older JobView left its database, if there is one.
pub fn database(data: &Path) -> Option<PathBuf> {
    // The app was called Jobcard at first.
    let all = [data.join("jobview.db"), data.with_file_name("io.github.danielfoord.jobcard").join("jobcard.db")];
    all.into_iter().find(|f| f.is_file())
}

/// Writes the old database as a project in `to`, which has to be new or empty.
pub fn import(database: &Path, to: &Path, data: &Path) -> Res<(Store, Report)> {
    let old = Old::read(database)?;
    let project = old.project()?;
    let fresh = !to.exists();
    let store = Store::create(to, data, &project)?;
    let differs = store.state().and_then(|now| {
        let (now, differs) = (&now, compare(&old, &now));
        if differs.is_empty() { Ok(now.parts.len()) } else { Err(format!("What was written isn't the same as the old list, so it was taken away again: {}", differs.join("; "))) }
    });
    if let Err(e) = differs {
        // All of it was made just now, in a folder that was empty.
        for name in ["jobview.toml", "parts.toml", "purchases.toml"] {
            let _ = std::fs::remove_file(to.join(name));
        }
        for name in ["orders", "models"] {
            let _ = std::fs::remove_dir_all(to.join(name));
        }
        if fresh {
            let _ = std::fs::remove_dir(to);
        }
        return Err(e);
    }
    let report = Report { parts: old.plan.items.len(), orders: old.plan.orders.len(), purchases: old.purchases.len(), models: old.models.len(), left_out: old.left_out };
    Ok((store, report))
}

/// Everything that differs between the old rows and the new project as it was read back.
fn compare(old: &Old, now: &State) -> Vec<String> {
    let mut wrong: Vec<String> = Vec::new();
    let mut check = |same: bool, what: &str| {
        if !same {
            wrong.push(what.into());
        }
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9 * a.abs().max(1.0);
    let plan = &old.plan;
    let keys =
        new_keys(plan.items.iter().map(|i| &i.key).chain(old.purchases.iter().map(|p| &p.part)).chain(plan.orders.iter().flat_map(|o| o.parts.keys().chain(o.needs.keys()))));
    fn known<'a>(keys: &'a HashMap<String, String>, k: &'a String) -> &'a String {
        keys.get(k).unwrap_or(k)
    }
    check((&now.name, known(&keys, &plan.root), &now.stages) == (&plan.name, &now.root, &plan.stages), "the project's name, root or stages");
    check(now.parts.iter().map(|i| &i.part.key).eq(plan.items.iter().map(|i| known(&keys, &i.key))), "which parts there are, or their order");
    let has = |comments: &str, note: &str| words(&shown(comments)).contains(&words(note));
    let issue = |comments: &str, issue: Option<u32>| {
        issue.is_none_or(|n| comments.contains(&format!("#{n}")) && (plan.tracker.is_empty() || comments.contains(&format!("({}{n})", plan.tracker))))
    };
    for (i, v) in plan.items.iter().zip(&now.parts) {
        let (n, what) = (&v.part, |part: &str| format!("{part} of {}", i.name));
        check(
            (&n.name, n.made, n.trial, n.shared, &n.category, &n.mpn, &n.unit) == (&i.name, i.made, i.trial, i.shared, &i.category, &i.mpn, &i.unit),
            &what("the name, kind, part number or unit"),
        );
        check(near(n.pack, i.pack) || i.pack == 0.0, &what("the pack size"));
        check((n.retired, n.replaced_by.as_ref()) == (old.is_retired(i), i.replaced_by.as_ref().map(|k| known(&keys, k))), &what("whether it is needed"));
        check(n.do_not_order_before == i.gate.as_ref().map(|g| order_key(old.stands[g].number)), &what("what it waits for"));
        check(has(&n.comments, &i.note) && issue(&n.comments, i.issue), &what("the note or issue"));
        check(v.sources.iter().map(|s| Source { id: 0, ..s.clone() }).eq(old.sources_of(i)), &what("the shops and prices"));
        check(v.searched == old.searched_of(i), &what("the search"));
        let bought = |here: bool| old.purchases.iter().filter(|p| p.part == i.key && (!here || p.arrived_on.is_some())).map(|p| p.quantity).sum::<f64>();
        let made: f64 = plan.orders.iter().filter(|o| o.item.as_ref() == Some(&i.key) && old.stands[&o.key].status == Some(Progress::Done)).map(|o| o.qty).sum();
        check(near(v.bought, bought(false)) && near(v.arrived, bought(true) + made), &what("how many were bought or are here"));
        let used: f64 = plan.orders.iter().filter_map(|o| o.parts.get(&i.key)).sum();
        check(near(v.needed, plan.orders.iter().filter_map(|o| o.needs.get(&i.key)).copied().fold(used, f64::max)), &what("how many are needed"));
        let (own, design): (Vec<_>, Vec<_>) = v.models.iter().partition(|m| m.id.is_some());
        check(design.iter().map(|m| (&m.name, &m.parts)).eq(i.models.iter().map(|m| (&m.file, &m.parts))), &what("the design's model files"));
        let mut files: Vec<_> = old.models.iter().filter(|m| m.0 == i.key).map(|m| std::fs::read(&m.2).ok()).collect();
        let mut copies: Vec<_> = own.iter().map(|m| m.path.as_ref().and_then(|p| std::fs::read(p).ok())).collect();
        files.sort();
        copies.sort();
        check(files == copies, &what("the model files"));
    }
    check(now.orders.len() == plan.orders.len(), "how many works orders there are");
    for o in &plan.orders {
        let s = &old.stands[&o.key];
        let Some(v) = now.orders.iter().find(|v| v.number == s.number) else {
            check(false, &format!("{} isn't there", order_key(s.number)));
            continue;
        };
        let (n, what) = (&v.order, |part: &str| format!("{part} of {}", order_key(s.number)));
        check(
            (&n.name, &n.stage, &n.file, &n.hold, n.makes.as_ref()) == (&o.name, &o.stage, &o.source, &o.hold, o.item.as_ref().map(|k| known(&keys, k))),
            &what("the name, stage, file, hold or product"),
        );
        check(near(n.quantity, o.qty) || o.qty == 0.0, &what("the quantity"));
        check(n.after.iter().eq(o.after.iter().map(|a| order_key(old.stands[a].number)).collect::<Vec<_>>().iter()), &what("what it waits for"));
        let same = |a: &Quantities, b: &Quantities| a.len() == b.len() && b.iter().all(|(k, q)| a.get(known(&keys, k)).is_some_and(|x| near(*x, *q)));
        check(same(&n.parts, &o.parts) && same(&n.needs, &o.needs), &what("the parts"));
        check(n.steps.iter().map(|x| (&x.text, x.done)).eq(o.steps.iter().map(|x| (x, s.ticks.contains(x)))), &what("the steps or ticks"));
        let status = match v.status {
            Status::Done => Some(Progress::Done),
            Status::Started => Some(Progress::Started),
            _ => None,
        };
        check((status, &n.started_on, &n.done_on) == (s.status, &s.started_on, &s.done_on), &what("the status or dates"));
        check(has(&n.comments, &o.note) && has(&n.comments, &s.notes) && issue(&n.comments, o.issue), &what("the notes or issue"));
    }
    let bought = |p: &Purchase| (p.quantity, p.paid, p.shop.clone(), p.ordered_on.clone(), p.arrived_on.clone());
    check(
        now.purchases.len() == old.purchases.len() && now.purchases.iter().zip(&old.purchases).all(|(a, b)| a.part == *known(&keys, &b.part) && bought(a) == bought(b)),
        "the purchases",
    );
    check(near(now.money.spent, old.purchases.iter().filter_map(|p| p.paid).sum()), "what was spent");
    let to_spend = plan.items.iter().zip(&now.parts).filter(|(i, _)| !i.made).map(|(i, v)| {
        let price = old.sources_of(i).first().filter(|s| s.currency == POUNDS).and_then(|s| s.price);
        price.unwrap_or(0.0) * ((v.needed - v.bought) / v.part.pack - 1e-6).ceil().max(0.0)
    });
    check(near(now.money.to_spend, to_spend.sum()), "what is still to be spent");
    // What goes into what was kept apart. Orders that had left the plan didn't count in it.
    let gone: HashSet<&String> = plan.orders.iter().filter(|o| old.gone.contains(&o.key)).filter_map(|o| o.item.as_ref()).map(|k| known(&keys, k)).collect();
    let count = |k: &String| !gone.contains(k);
    let lines: HashMap<_, _> = plan.lines.iter().map(|l| ((known(&keys, &l.parent), known(&keys, &l.child)), l.qty)).filter(|((parent, _), _)| count(parent)).collect();
    let listed: Vec<_> = now.lines.iter().filter(|l| count(&l.parent)).collect();
    check(listed.len() == lines.len() && listed.iter().all(|l| lines.get(&(&l.parent, &l.child)).is_some_and(|q| near(*q, l.quantity))), "what goes into what");
    wrong
}

#[cfg(test)]
mod tests;

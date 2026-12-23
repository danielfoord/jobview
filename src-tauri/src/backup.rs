//! A copy of everything the user recorded, off this computer: in Google Drive, or in a folder that another program
//! copies, such as iCloud Drive's, which is used unless the user chose.
//!
//! ```text
//! JobView/jobview.db        as it is now
//! JobView/jobview.models/   the model files the user added; never removed
//! JobView/versions/         the last copy of each day: 30 days, then one a month
//! ```
//!
//! A new or older database must never replace a good copy. So every copy has an id, and the database remembers
//! the id of the copy it last wrote. If the folder holds any other, nothing is written until the user has chosen.

use crate::cloud;
use crate::google::Google;
use crate::place::{Folder, Place, Res, io};
use crate::store::{self, Store, get, set, sql};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// In place of a folder, in the settings and for the page.
const GOOGLE: &str = "google-drive:";

const LATEST: &str = "jobview.db";
const MODELS: &str = "jobview.models/";
const VERSIONS: &str = "versions/";
const DAYS: usize = 30;

#[derive(Serialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    #[default]
    Checking,
    Off,
    /// Nothing was recorded yet, so there is nothing to save.
    Empty,
    Saved,
    /// The folder holds a copy that this database didn't write.
    Found,
    Failed,
}

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
pub struct View {
    pub state: Stand,
    pub folder: Option<String>,
    /// The folder that is used if none is chosen, if this computer has it.
    pub usual: Option<String>,
    /// When the copy in the folder was made.
    pub at: Option<String>,
    pub holds: Option<Holds>,
    /// Nothing has been recorded in the database here.
    pub fresh: bool,
    pub versions: Vec<String>,
    pub error: Option<String>,
    /// Whether iCloud has all of it. Nothing if the folder isn't in iCloud.
    pub uploaded: Option<bool>,
    /// Why not, as macOS puts it.
    pub upload_error: Option<String>,
    /// Whether signing in to Google is possible: this JobView has a Google client.
    pub google: bool,
    /// Where a database that couldn't be read was put.
    pub damaged: Option<String>,
}

/// What is in a copy, to recognise it by.
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Holds {
    pub done: i64,
    pub started: i64,
    pub purchases: i64,
    /// Shops and prices.
    pub prices: i64,
    pub models: i64,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Now,
    /// The copy in the folder, or the named one of `versions`, in place of what is here.
    Restore {
        version: Option<String>,
    },
    /// What is here, in place of the copy in the folder, which moves to `versions`.
    Keep,
    Folder {
        path: String,
    },
    Usual,
    /// Signs in, in the browser, and saves there from then on.
    Google,
    /// The file that Google gives for a new client.
    GoogleClient {
        path: String,
    },
    GoogleSignOut,
    Off,
}

pub struct Backup {
    db: PathBuf,
    usual: Option<PathBuf>,
    damaged: Option<PathBuf>,
    google: Google,
    last: Mutex<View>,
}

fn now(db: &Connection, format: &str) -> Res<String> {
    db.query_row("SELECT strftime(?1, 'now', 'localtime')", [format], |r| r.get(0)).map_err(sql)
}

fn holds(db: &Connection) -> Res<Holds> {
    // A copy that an older JobView saved still has its sources in `price`.
    let older: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'price')", [], |r| r.get(0)).map_err(sql)?;
    let sources = if older { "price" } else { "source" };
    db.query_row(
        &format!(
            "SELECT (SELECT count(*) FROM order_state WHERE status = 'done'), (SELECT count(*) FROM order_state WHERE status = 'started'),
            (SELECT count(*) FROM purchase), (SELECT count(*) FROM {sources}), (SELECT count(*) FROM model)"
        ),
        [],
        |r| Ok(Holds { done: r.get(0)?, started: r.get(1)?, purchases: r.get(2)?, prices: r.get(3)?, models: r.get(4)? }),
    )
    .map_err(sql)
}

fn is_fresh(db: &Connection) -> Res<bool> {
    let nothing_done: bool = db
        .query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM order_state) AND NOT EXISTS (SELECT 1 FROM step_done) AND NOT EXISTS (SELECT 1 FROM sourced) AND NOT EXISTS (SELECT 1 FROM searched)
            AND NOT EXISTS (SELECT 1 FROM purchase) AND NOT EXISTS (SELECT 1 FROM model)",
            [],
            |r| r.get(0),
        )
        .map_err(sql)?;
    // A changed list is the user's work too.
    Ok(nothing_done && store::is_untouched(db)?)
}

/// Changes with anything in the database, except the notes about the backup itself.
fn digest(db: &Connection) -> Res<String> {
    let mut hash = DefaultHasher::new();
    let mut names = db.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map_err(sql)?;
    let names = names.query_map([], |r| r.get::<_, String>(0)).and_then(Iterator::collect::<Result<Vec<_>, _>>).map_err(sql)?;
    for name in names {
        name.hash(&mut hash);
        let but = if name == "setting" { "WHERE key NOT LIKE 'backup%'" } else { "" };
        let mut all = db.prepare(&format!("SELECT * FROM \"{name}\" {but}")).map_err(sql)?;
        let width = all.column_count();
        let mut rows = all.query([]).map_err(sql)?;
        while let Some(row) = rows.next().map_err(sql)? {
            for n in 0..width {
                match row.get_ref(n).map_err(sql)? {
                    ValueRef::Null => 0u8.hash(&mut hash),
                    ValueRef::Integer(v) => (1u8, v).hash(&mut hash),
                    ValueRef::Real(v) => (2u8, v.to_bits()).hash(&mut hash),
                    ValueRef::Text(v) | ValueRef::Blob(v) => (3u8, v).hash(&mut hash),
                }
            }
        }
    }
    Ok(format!("{:016x}", hash.finish()))
}

fn model_files(db: &Connection) -> Res<Vec<String>> {
    let mut all = db.prepare("SELECT id || '.' || extension FROM model").map_err(sql)?;
    all.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(sql)
}

/// `jobview-2026-12-23.db`: one that JobView made, and may remove.
fn is_daily(name: &str) -> bool {
    let day = name.strip_prefix("jobview-").and_then(|n| n.strip_suffix(".db")).unwrap_or_default();
    day.len() == 10 && day.char_indices().all(|(n, c)| if n == 4 || n == 7 { c == '-' } else { c.is_ascii_digit() })
}

fn versions(files: &HashMap<String, u64>) -> Vec<String> {
    let mut all: Vec<_> =
        files.keys().filter_map(|n| n.strip_prefix(VERSIONS)).filter(|n| n.starts_with("jobview-") && n.ends_with(".db") && !n.contains('/')).map(String::from).collect();
    all.sort_by(|a, b| b.cmp(a));
    all
}

/// The daily copies that have had their time: all but the newest, and the first of each month.
fn outdated(newest_first: &[String]) -> Vec<&String> {
    let old: Vec<_> = newest_first.iter().filter(|n| is_daily(n)).skip(DAYS).collect();
    old.iter().enumerate().filter(|(n, name)| old.get(n + 1).is_some_and(|before| before[..15] == name[..15])).map(|(_, name)| *name).collect()
}

/// A folder to work in, gone afterwards.
struct Desk(PathBuf);

impl std::ops::Deref for Desk {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Files copied from the backup to this computer, ready to be taken on.
struct Fetched {
    dir: Desk,
    /// The id of the newest copy in the folder.
    newest: Option<String>,
    /// The highest number a model file in the folder has.
    highest: i64,
    missing: usize,
}

impl Backup {
    /// `usual`: where to, unless the user chose. Its parent must exist, or it isn't used.
    pub fn new(db: PathBuf, usual: Option<PathBuf>, damaged: Option<PathBuf>) -> Self {
        let usual = usual.filter(|u| u.parent().is_some_and(Path::is_dir));
        Self { google: Google::new(&db), db, usual, damaged, last: Mutex::default() }
    }

    /// As last seen. Doesn't wait for the folder, which can be slow.
    pub fn last(&self) -> View {
        self.last.lock().map(|v| v.clone()).unwrap_or_default()
    }

    /// Saves whenever something has changed, whichever program changed it. Never returns.
    pub fn watch(&self, mut changed: impl FnMut()) {
        let db = Connection::open(&self.db);
        let version = || db.as_ref().ok().and_then(|db| db.pragma_query_value(None, "data_version", |r| r.get::<_, i64>(0)).ok());
        let (mut seen, mut looked) = (None, Instant::now());
        loop {
            let version = version();
            // The folder can change too: a disk connected, a copy from another computer.
            let again = Duration::from_secs(match self.last() {
                View { state: Stand::Saved, uploaded: Some(false), upload_error: None, .. } => 5,
                View { state: Stand::Saved, uploaded: None | Some(true), .. } => 300,
                _ => 30,
            });
            if seen.is_none() || version != seen || looked.elapsed() >= again {
                let before = self.last();
                if self.run() != before {
                    changed();
                }
                (seen, looked) = (version.or(Some(0)), Instant::now());
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// Looks, and saves if there is something new.
    pub fn run(&self) -> View {
        let mut view = View {
            usual: self.usual.as_ref().map(|u| u.to_string_lossy().into_owned()),
            damaged: self.damaged.as_ref().map(|d| d.to_string_lossy().into_owned()),
            google: self.google.has_client(),
            ..View::default()
        };
        if let Err(e) = self.save(&mut view) {
            (view.state, view.error) = (Stand::Failed, Some(e));
        }
        if view.state == Stand::Saved {
            self.look_up(&mut view);
        }
        if let Ok(mut last) = self.last.lock() {
            *last = view.clone();
        }
        view
    }

    fn look_up(&self, view: &mut View) {
        let Some(folder) = view.folder.as_ref() else { return };
        if folder == GOOGLE {
            // It has said so itself.
            view.uploaded = Some(true);
            return;
        }
        let folder = PathBuf::from(folder);
        let models = self.open().and_then(|db| model_files(&db)).unwrap_or_default();
        let files = std::iter::once(folder.join("jobview.db")).chain(models.iter().map(|m| folder.join("jobview.models").join(m)));
        for state in files.filter_map(|f| cloud::uploaded(&f)) {
            view.uploaded = Some(view.uploaded.unwrap_or(true) && state == Ok(true));
            view.upload_error = view.upload_error.take().or(state.err());
        }
    }

    fn open(&self) -> Res<Connection> {
        Connection::open(&self.db).map_err(sql)
    }

    fn folder(&self, db: &Connection) -> Res<Option<PathBuf>> {
        Ok(match get(db, "backup_folder")? {
            Some(chosen) if chosen.is_empty() => None,
            Some(chosen) => Some(chosen.into()),
            None => self.usual.clone(),
        })
    }

    fn place(&self, folder: &Path) -> Box<dyn Place + '_> {
        if folder == Path::new(GOOGLE) { Box::new(&self.google) } else { Box::new(Folder(folder.into())) }
    }

    /// One program at a time. Free again when the file is dropped.
    fn lock(&self) -> Res<File> {
        let file = self.db.with_extension("lock");
        let lock = File::create(&file).map_err(io(&file))?;
        lock.lock().map_err(io(&file))?;
        Ok(lock)
    }

    /// A copy of the database here, should a newer version of the app spoil it.
    pub fn before_update(&self, version: &str) -> Res<()> {
        let copy = aside(&self.db, &format!("before-{version}"))?;
        if copy.exists() {
            fs::remove_file(&copy).map_err(io(&copy))?;
        }
        store::copy(&self.db, &copy)
    }

    /// An empty folder next to the database, to work in while locked.
    fn desk(&self) -> Res<Desk> {
        let dir = self.db.with_extension("backup");
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(io(&dir))?;
        }
        fs::create_dir_all(&dir).map_err(io(&dir))?;
        Ok(Desk(dir))
    }

    /// Copied here first: SQLite would leave files of its own next to one it opens.
    fn read(&self, place: &dyn Place, name: &str, desk: &Path) -> Res<Connection> {
        let here = desk.join("read.db");
        place.fetch(name, &here)?;
        let db = Connection::open(&here).map_err(sql)?;
        let sound: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)).map_err(|e| format!("The backup {name} can't be read: {e}"))?;
        if sound == "ok" { Ok(db) } else { Err(format!("The backup {name} is damaged: {sound}")) }
    }

    fn save(&self, view: &mut View) -> Res<()> {
        let _lock = self.lock()?;
        let db = self.open()?;
        view.fresh = is_fresh(&db)?;
        let Some(folder) = self.folder(&db)? else {
            view.state = Stand::Off;
            return Ok(());
        };
        view.folder = Some(folder.to_string_lossy().into_owned());
        let place = self.place(&folder);
        let mut files = place.files()?;
        view.versions = versions(&files);
        let desk = self.desk()?;
        let theirs = if files.contains_key(LATEST) {
            let copy = self.read(&*place, LATEST, &desk)?;
            view.at = get(&copy, "backup_at")?;
            view.holds = Some(holds(&copy)?);
            Some(get(&copy, "backup_id")?.unwrap_or_default())
        } else {
            None
        };
        let (id, was) = (get(&db, "backup_id")?, get(&db, "backup_was")?);
        if theirs.is_some() && theirs != id && theirs != was {
            view.state = Stand::Found;
            return Ok(());
        }
        if view.fresh && theirs.is_none() {
            view.state = Stand::Empty;
            return Ok(());
        }

        let models = self.db.with_extension("models");
        for name in model_files(&db)? {
            let (from, to) = (models.join(&name), format!("{MODELS}{name}"));
            if let Ok(meta) = fs::metadata(&from)
                && files.get(&to) != Some(&meta.len())
            {
                place.store(&from, &to)?;
            }
        }
        let sum = digest(&db)?;
        if theirs.is_some() && theirs == id && get(&db, "backup_digest")?.as_ref() == Some(&sum) {
            view.state = Stand::Saved;
            return Ok(());
        }

        // Both ids first: if it stops halfway, whichever copy is in the folder is still known.
        let new: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0)).map_err(sql)?;
        let at = now(&db, "%Y-%m-%d %H:%M")?;
        let tx = db.unchecked_transaction().map_err(sql)?;
        set(&tx, "backup_was", theirs.as_deref())?;
        set(&tx, "backup_id", Some(&new))?;
        set(&tx, "backup_at", Some(&at))?;
        tx.commit().map_err(sql)?;
        let copy = desk.join("copy.db");
        store::copy(&self.db, &copy)?;
        // What the copy holds, which may be newer than the sum above.
        let sum = digest(&self.read(&Folder(desk.to_path_buf()), "copy.db", &desk)?)?;
        let today = format!("{VERSIONS}jobview-{}.db", &at[..10]);
        place.store(&copy, LATEST)?;
        place.store(&copy, &today)?;
        set(&db, "backup_digest", Some(&sum))?;
        files.insert(today, 0);
        view.versions = versions(&files);
        for old in outdated(&view.versions) {
            // One that stays is tried again tomorrow.
            let _ = place.remove(&format!("{VERSIONS}{old}"));
        }
        let gone: Vec<_> = outdated(&view.versions).into_iter().cloned().collect();
        view.versions.retain(|v| !gone.contains(v));
        (view.state, view.at, view.holds) = (Stand::Saved, Some(at), Some(holds(&db)?));
        Ok(())
    }

    /// What the user chose. Says how many model files the backup lacked, if it was restored.
    pub fn act(&self, action: Action, store: &Mutex<Store>, plan: &crate::plan::Snapshot) -> Res<usize> {
        let mut missing = 0;
        match action {
            Action::Now => {}
            Action::Restore { version } => {
                let _lock = self.lock()?;
                // From the folder without holding up the window: it can be slow.
                let fetched = self.fetch(version.as_deref())?;
                missing = fetched.missing;
                let mut store = store.lock().map_err(|_| "JobView hit an error. Restart it.")?;
                self.take_on(&fetched, &mut store)?;
                store.load(plan)?;
            }
            Action::Keep => {
                let _lock = self.lock()?;
                let db = self.open()?;
                let folder = self.folder(&db)?.ok_or("No backup folder is chosen.")?;
                let place = self.place(&folder);
                let files = place.files()?;
                let aside = format!("{VERSIONS}jobview-{}-replaced", now(&db, "%Y-%m-%d-%H%M%S")?);
                for name in files.keys().filter_map(|n| n.strip_prefix(MODELS)) {
                    place.rename(&format!("{MODELS}{name}"), &format!("{aside}.models/{name}"))?;
                }
                place.rename(LATEST, &format!("{aside}.db"))?;
            }
            Action::Folder { path } => {
                let path = PathBuf::from(path);
                if !path.is_absolute() || !path.is_dir() {
                    return Err("That isn't a folder.".into());
                }
                let own = if path.join("jobview.db").is_file() { path } else { path.join("JobView") };
                if self.db.parent().is_some_and(|dir| own.starts_with(dir)) {
                    return Err("That is where the database is. A backup must be somewhere else.".into());
                }
                set(&self.open()?, "backup_folder", Some(&own.to_string_lossy()))?;
            }
            Action::Usual => set(&self.open()?, "backup_folder", None)?,
            Action::Google => {
                self.google.sign_in(|url| tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| format!("Can't open the browser: {e}")))?;
                set(&self.open()?, "backup_folder", Some(GOOGLE))?;
            }
            Action::GoogleClient { path } => self.google.set_client(Path::new(&path))?,
            Action::GoogleSignOut => {
                set(&self.open()?, "backup_folder", Some(""))?;
                self.google.sign_out()?;
            }
            Action::Off => set(&self.open()?, "backup_folder", Some(""))?,
        }
        self.run();
        Ok(missing)
    }

    fn fetch(&self, version: Option<&str>) -> Res<Fetched> {
        let folder = self.folder(&self.open()?)?.ok_or("No backup folder is chosen.")?;
        let place = self.place(&folder);
        let files = place.files()?;
        let from = version.map_or(LATEST.to_string(), |v| format!("{VERSIONS}{v}"));
        if !files.contains_key(&from) || version.is_some_and(|v| !versions(&files).iter().any(|n| n == v)) {
            return Err("There is no such backup.".into());
        }
        let dir = self.desk()?;
        // A newest copy that can't be read mustn't keep an older one from being restored.
        let newest =
            if files.contains_key(LATEST) { self.read(&*place, LATEST, &dir).ok().map(|db| get(&db, "backup_id").map(Option::unwrap_or_default)).transpose()? } else { None };
        let copy = self.read(&*place, &from, &dir)?;
        // One that was replaced has model files of its own.
        let own = format!("{}.models/", from.trim_end_matches(".db"));
        let models = if files.keys().any(|n| n.starts_with(&own)) { own } else { MODELS.into() };
        let to = dir.join("models");
        fs::create_dir_all(&to).map_err(io(&to))?;
        let mut missing = 0;
        for name in model_files(&copy)? {
            let from = format!("{models}{name}");
            if files.contains_key(&from) {
                place.fetch(&from, &to.join(&name))?;
            } else {
                missing += 1;
            }
        }
        let highest = files.keys().filter_map(|n| n.strip_prefix(MODELS)?.split('.').next()?.parse().ok()).max().unwrap_or(0);
        Ok(Fetched { dir, newest, highest, missing })
    }

    fn take_on(&self, fetched: &Fetched, store: &mut Store) -> Res<()> {
        let models = self.db.with_extension("models");
        let kept = (get(store.db(), "backup_folder")?, get(store.db(), "folder")?);
        // What is here goes aside, never away.
        let aside = aside(&self.db, &format!("before-restore-{}", now(store.db(), "%Y-%m-%d-%H%M%S")?))?;
        if !is_fresh(store.db())? {
            store::copy(&self.db, &aside)?;
        }
        store.replace(&fetched.dir.join("read.db"))?;
        if models.exists() {
            fs::rename(&models, aside.with_extension("models")).map_err(io(&models))?;
        }
        fs::rename(fetched.dir.join("models"), &models).map_err(io(&models))?;

        let db = store.db();
        // An older copy than the newest is still of the same line, and the next one goes on top of it.
        set(db, "backup_was", fetched.newest.as_deref())?;
        set(db, "backup_digest", None)?;
        set(db, "backup_folder", kept.0.as_deref())?;
        if let Some(folder) = kept.1 {
            set(db, "folder", Some(&folder))?;
        }
        // The folder has files of later models. A new one mustn't get the number of one of those.
        let known: Option<i64> = db.query_row("SELECT seq FROM sqlite_sequence WHERE name = 'model'", [], |r| r.get(0)).optional().map_err(sql)?;
        match known {
            Some(seq) if seq < fetched.highest => db.execute("UPDATE sqlite_sequence SET seq = ?1 WHERE name = 'model'", [fetched.highest]).map_err(sql)?,
            None if fetched.highest > 0 => db.execute("INSERT INTO sqlite_sequence VALUES ('model', ?1)", [fetched.highest]).map_err(sql)?,
            _ => 0,
        };
        Ok(())
    }
}

/// A place for what is replaced: `backups` next to the database.
pub(crate) fn aside(db: &Path, name: &str) -> Res<PathBuf> {
    let dir = db.with_file_name("backups");
    fs::create_dir_all(&dir).map_err(io(&dir))?;
    Ok(dir.join(format!("{name}.db")))
}

/// Opens the database. One that is damaged is put aside, so that the app starts and can offer the backup.
pub fn open(file: &Path) -> Res<(Store, Option<PathBuf>)> {
    let sound = |s: &Store| {
        s.db().query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)).map_err(sql).and_then(|t| if t == "ok" { Ok(()) } else { Err(format!("malformed: {t}")) })
    };
    match Store::open(file).and_then(|s| sound(&s).map(|()| s)) {
        Ok(store) => Ok((store, None)),
        Err(e) if e.contains("malformed") || e.contains("not a database") => {
            let seconds = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs());
            let to = aside(file, &format!("damaged-{seconds}"))?;
            fs::rename(file, &to).map_err(io(file))?;
            // What SQLite had not finished belongs to that file, not to the new one.
            for end in ["-journal", "-wal", "-shm"] {
                let with = |p: &Path| PathBuf::from(format!("{}{end}", p.display()));
                if with(file).exists() {
                    fs::rename(with(file), with(&to)).map_err(io(file))?;
                }
            }
            Ok((Store::open(file)?, Some(to)))
        }
        Err(e) => Err(e),
    }
}

/// `JobView` in iCloud Drive, on a Mac that has it.
pub fn usual() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    Some(dirs::home_dir()?.join("Library/Mobile Documents/com~apple~CloudDocs/JobView"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Change;

    /// A computer with a database, and a folder that several can share.
    struct Computer {
        dir: PathBuf,
        backup: Backup,
        store: Mutex<Store>,
    }

    /// Not on Windows, which keeps the files of a database that is still open.
    fn clear(root: &Path) {
        let _ = fs::remove_dir_all(root);
    }

    fn cloud(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jobview-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("cloud")).unwrap();
        dir
    }

    fn computer(root: &Path, name: &str) -> Computer {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("jobview.db");
        let (mut store, damaged) = open(&file).unwrap();
        store.load(&crate::project().unwrap()).unwrap();
        Computer { dir, backup: Backup::new(file, Some(root.join("cloud/JobView")), damaged), store: Mutex::new(store) }
    }

    impl Computer {
        fn price(&self, price: f64) {
            let mut store = self.store.lock().unwrap();
            let item = store.state().unwrap().items.iter().find(|i| !i.item.made).unwrap().item.key.clone();
            store.change(Change::Price { item, price: Some(price), supplier: "Shop".into(), url: String::new() }).unwrap();
        }
        fn priced(&self) -> Option<f64> {
            self.store.lock().unwrap().state().unwrap().items.iter().find(|i| !i.item.made).unwrap().item.price
        }
        fn add_model(&self, text: &str) {
            let file = self.dir.join("part.stl");
            fs::write(&file, text).unwrap();
            let mut store = self.store.lock().unwrap();
            let item = store.state().unwrap().items[0].item.key.clone();
            store.change(Change::AddModel { item, path: file.to_string_lossy().into() }).unwrap();
        }
        fn models(&self) -> Vec<String> {
            let state = self.store.lock().unwrap().state().unwrap();
            state.items[0].models.iter().filter(|m| m.id.is_some()).map(|m| fs::read_to_string(m.path.as_ref().unwrap()).unwrap()).collect()
        }
        fn act(&self, action: Action) -> Res<usize> {
            self.backup.act(action, &self.store, &crate::project().unwrap())
        }
    }

    #[test]
    fn a_lost_database_comes_back_with_its_models() {
        let root = cloud("lost");
        let old = computer(&root, "old");
        assert_eq!(old.backup.run().state, Stand::Empty);
        old.price(12.5);
        old.add_model("solid one");
        assert_eq!(old.backup.run().state, Stand::Saved);

        // Both the database and the models are gone. Looking must not touch the copy.
        let new = computer(&root, "new");
        let before = fs::read(root.join("cloud/JobView/jobview.db")).unwrap();
        let view = new.backup.run();
        assert_eq!((view.state, view.fresh), (Stand::Found, true));
        assert_eq!(view.holds.map(|h| (h.prices, h.models)), Some((1, 1)));
        new.price(99.0);
        assert_eq!(new.backup.run().state, Stand::Found);
        assert_eq!(fs::read(root.join("cloud/JobView/jobview.db")).unwrap(), before);

        assert_eq!(new.act(Action::Restore { version: None }).unwrap(), 0);
        assert_eq!((new.priced(), new.models()), (Some(12.5), vec!["solid one".to_string()]));
        assert_eq!(new.backup.last().state, Stand::Saved);
        // What had been recorded in between is aside.
        assert!(fs::read_dir(new.dir.join("backups")).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "db")));
        new.price(13.0);
        assert_eq!(new.backup.run().state, Stand::Saved);
        // The first computer sees that the other went on.
        old.price(1.0);
        assert_eq!(old.backup.run().state, Stand::Found);
        clear(&root);
    }

    #[test]
    fn it_saves_only_what_is_new() {
        let root = cloud("new");
        let one = computer(&root, "one");
        one.price(1.0);
        one.backup.run();
        let id = || get(&one.backup.open().unwrap(), "backup_id").unwrap();
        let first = id();
        assert_eq!(one.backup.run().state, Stand::Saved);
        assert_eq!(id(), first);
        one.price(2.0);
        assert_eq!(one.backup.run().state, Stand::Saved);
        assert_ne!(id(), first);
        clear(&root);
    }

    #[test]
    fn a_save_that_stopped_halfway_goes_on() {
        let root = cloud("half");
        let one = computer(&root, "one");
        one.price(1.0);
        one.backup.run();
        let copy = root.join("cloud/JobView/jobview.db");
        let old = fs::read(&copy).unwrap();
        one.price(2.0);
        one.backup.run();
        for _ in 0..3 {
            fs::write(&copy, &old).unwrap(); // the new one never got there
            set(&one.backup.open().unwrap(), "backup_digest", None).unwrap();
            assert_eq!(one.backup.run().state, Stand::Saved);
        }
        clear(&root);
    }

    #[test]
    fn an_older_version_can_be_restored_and_gone_on_from() {
        let root = cloud("older");
        let one = computer(&root, "one");
        one.add_model("solid one");
        one.price(1.0);
        one.backup.run();
        let days = root.join("cloud/JobView/versions");
        let today = one.backup.last().versions[0].clone();
        fs::rename(days.join(today), days.join("jobview-2020-01-01.db")).unwrap();
        one.price(2.0);
        one.add_model("solid two");
        one.backup.run();
        one.act(Action::Restore { version: Some("jobview-2020-01-01.db".into()) }).unwrap();
        assert_eq!((one.priced(), one.models()), (Some(1.0), vec!["solid one".to_string()]));
        assert_eq!(one.backup.last().state, Stand::Saved);
        // A new model doesn't take the place of one that only the later version knows.
        one.add_model("solid three");
        one.backup.run();
        let kept: Vec<_> = (1..=3).map(|n| fs::read_to_string(root.join(format!("cloud/JobView/jobview.models/{n}.stl"))).unwrap()).collect();
        assert_eq!(kept, ["solid one", "solid two", "solid three"]);
        assert!(one.act(Action::Restore { version: Some("../jobview.db".into()) }).is_err());
        clear(&root);
    }

    #[test]
    fn keeping_what_is_here_keeps_the_other_copy_too() {
        let root = cloud("keep");
        let (one, two) = (computer(&root, "one"), computer(&root, "two"));
        one.price(1.0);
        one.add_model("solid one");
        one.backup.run();
        two.price(2.0);
        two.add_model("solid two");
        assert_eq!(two.backup.run().state, Stand::Found);
        two.act(Action::Keep).unwrap();
        assert_eq!(two.backup.last().state, Stand::Saved);
        let replaced = two.backup.last().versions.into_iter().find(|v| v.ends_with("-replaced.db")).unwrap();
        two.act(Action::Restore { version: Some(replaced) }).unwrap();
        assert_eq!((two.priced(), two.models()), (Some(1.0), vec!["solid one".to_string()]));
        clear(&root);
    }

    #[test]
    fn a_damaged_database_goes_aside() {
        let root = cloud("damaged");
        let one = computer(&root, "one");
        one.price(1.0);
        one.backup.run();
        drop(one);
        fs::write(root.join("one/jobview.db"), "not a database, whatever it was before that. ".repeat(40)).unwrap();
        let one = computer(&root, "one");
        let view = one.backup.run();
        assert_eq!((view.state, view.fresh, view.damaged.is_some()), (Stand::Found, true, true));
        one.act(Action::Restore { version: None }).unwrap();
        assert_eq!(one.priced(), Some(1.0));
        clear(&root);
    }

    #[test]
    fn a_folder_that_is_gone_is_said() {
        let root = cloud("gone");
        let one = computer(&root, "one");
        one.price(1.0);
        fs::create_dir(root.join("disk")).unwrap();
        one.act(Action::Folder { path: root.join("disk").to_string_lossy().into() }).unwrap();
        assert!(root.join("disk/JobView/jobview.db").is_file());
        fs::remove_dir_all(root.join("disk")).unwrap();
        let view = one.backup.run();
        assert!(view.state == Stand::Failed && view.error.unwrap().contains("Is the disk connected?"));
        assert!(!root.join("disk").exists());
        one.act(Action::Off).unwrap();
        assert_eq!(one.backup.last().state, Stand::Off);
        assert!(one.act(Action::Folder { path: one.dir.to_string_lossy().into() }).is_err());
        clear(&root);
    }

    #[test]
    fn google_drive_keeps_it_as_well() {
        let (root, server) = (cloud("google"), crate::google::fake::start());
        let signed_in = |name: &str| {
            let mut c = computer(&root, name);
            c.backup.google = server.google(&c.backup.db);
            c.backup.google.sign_in(crate::google::fake::browser("code=x")).unwrap();
            set(&c.backup.open().unwrap(), "backup_folder", Some(GOOGLE)).unwrap();
            c
        };
        let old = signed_in("old");
        assert_eq!(old.backup.run().state, Stand::Empty);
        old.price(12.5);
        old.add_model("solid one");
        let view = old.backup.run();
        assert_eq!((view.state, view.uploaded, view.error), (Stand::Saved, Some(true), None));
        // The model, the newest and the day's. Then nothing, for nothing is new.
        assert_eq!(server.drive.lock().unwrap().uploads, 3);
        old.backup.run();
        assert_eq!(server.drive.lock().unwrap().uploads, 3);

        let new = signed_in("new");
        assert_eq!(new.backup.run().state, Stand::Found);
        assert_eq!(new.act(Action::Restore { version: None }).unwrap(), 0);
        assert_eq!((new.priced(), new.models(), new.backup.last().state), (Some(12.5), vec!["solid one".to_string()], Stand::Saved));
        new.price(13.0);
        assert_eq!(new.backup.run().state, Stand::Saved);

        old.price(1.0);
        assert_eq!(old.backup.run().state, Stand::Found);
        old.act(Action::Keep).unwrap();
        assert_eq!(old.backup.last().state, Stand::Saved);
        let replaced = old.backup.last().versions.into_iter().find(|v| v.ends_with("-replaced.db")).unwrap();
        old.act(Action::Restore { version: Some(replaced) }).unwrap();
        assert_eq!((old.priced(), old.models()), (Some(13.0), vec!["solid one".to_string()]));

        server.drive.lock().unwrap().full = true;
        old.price(3.0);
        let view = old.backup.run();
        assert!(view.state == Stand::Failed && view.error.unwrap().contains("Drive is full"));
        old.act(Action::GoogleSignOut).unwrap();
        assert_eq!(old.backup.last().state, Stand::Off);
        clear(&root);
    }

    #[test]
    fn old_days_thin_out_to_months() {
        let mut all: Vec<_> = (1..=12).flat_map(|m| (1..=28).map(move |d| format!("jobview-2026-{m:02}-{d:02}.db"))).collect();
        all.push("jobview-2026-01-05-120000-replaced.db".into());
        all.sort_by(|a, b| b.cmp(a));
        let gone = outdated(&all);
        let left: Vec<_> = all.iter().filter(|n| !gone.contains(n)).collect();
        assert_eq!(left.len(), DAYS + 11 + 1);
        assert!(left.iter().any(|n| *n == "jobview-2026-01-01.db") && left.iter().any(|n| n.ends_with("-replaced.db")));
    }

    #[test]
    fn a_copy_from_before_there_were_several_sources_can_still_be_told_apart() {
        let store = Store::in_memory().unwrap();
        assert_eq!(holds(store.db()).unwrap().prices, 0);
        store.db().execute_batch("DROP TABLE source; CREATE TABLE price (item TEXT PRIMARY KEY); INSERT INTO price VALUES ('a'), ('b')").unwrap();
        assert_eq!(holds(store.db()).unwrap().prices, 2);
    }
}

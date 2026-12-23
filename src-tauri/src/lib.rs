pub mod backup;
pub mod claude;
mod cloud;
mod google;
pub mod log;
mod mcp;
#[cfg(target_os = "macos")]
mod menu;
mod place;
pub mod plan;
mod process;
pub mod repo;
pub mod stepview;
pub mod store;
mod theme;
mod updates;

use backup::Backup;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use store::{Change, State, Store};
use tauri::{Emitter, Manager};

/// The CJ4 project as last read by `npm run snapshot`.
pub const PROJECT: &str = include_str!("../../projects/cj4/snapshot.json");

/// As in tauri.conf.json. Names the folder with the data.
const IDENTIFIER: &str = "io.github.danielfoord.jobview";

pub fn project() -> Result<plan::Snapshot, String> {
    serde_json::from_str(PROJECT).map_err(|e| format!("snapshot.json: {e}"))
}

struct Shared(Mutex<Store>);

impl Shared {
    fn get(&self) -> Result<MutexGuard<'_, Store>, String> {
        self.0.lock().map_err(|_| "JobView hit an error. Restart it.".into())
    }
}

#[tauri::command]
fn load(store: tauri::State<Shared>) -> Result<State, String> {
    let state = store.get()?.state()?;
    eprintln!("[jobview] sent the plan"); // scripts/smoke.mjs waits for this
    Ok(state)
}

#[tauri::command]
fn change(store: tauri::State<Shared>, change: Change) -> Result<State, String> {
    store.get()?.change(change)
}

/// What a change would do. Leaves everything as it is.
#[tauri::command]
fn preview(store: tauri::State<Shared>, change: Change) -> Result<store::Done, String> {
    store.get()?.make(change, true)
}

#[tauri::command]
fn history(store: tauri::State<Shared>) -> Result<Vec<store::Entry>, String> {
    store.get()?.history()
}

/// The page tells what it couldn't show.
#[tauri::command]
fn log_error(log: tauri::State<log::Log>, text: String) {
    log.write(&text);
}

#[tauri::command]
fn show_log(log: tauri::State<log::Log>) -> Result<(), String> {
    log.show()
}

#[tauri::command]
fn backup_state(backup: tauri::State<Arc<Backup>>) -> backup::View {
    backup.last()
}

/// Says how many model files were missing, if it restored.
#[tauri::command]
async fn back_up(app: tauri::AppHandle, action: backup::Action) -> Result<usize, String> {
    let work = move || app.state::<Arc<Backup>>().act(action, &app.state::<Shared>().0, &project()?);
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn claude_state() -> Result<claude::View, String> {
    tauri::async_runtime::spawn_blocking(|| claude::Claude::find()?.view()).await.map_err(|e| e.to_string())?
}

/// Adds JobView to Claude Code, or takes it out.
#[tauri::command]
async fn set_claude(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || claude::Claude::find()?.set(on)).await.map_err(|e| e.to_string())?
}

/// The project's folder and its repository. `look`: asks the server first, which can take a while.
#[tauri::command]
async fn repo_state(store: tauri::State<'_, Shared>, look: bool) -> Result<repo::View, String> {
    let (folder, plan) = store.get()?.connection()?;
    tauri::async_runtime::spawn_blocking(move || repo::view(folder.as_deref(), &plan, look)).await.map_err(|e| e.to_string())
}

/// The shapes in one of an item's model files, for `src/viewer.ts`.
#[tauri::command]
async fn mesh(store: tauri::State<'_, Shared>, item: String, n: usize) -> Result<tauri::ipc::Response, String> {
    let model = store.get()?.model(&item, n)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || stepview::mesh(&model)).await.map_err(|e| format!("Can't read that file: {e}"))?;
    bytes.map(tauri::ipc::Response::new)
}

#[tauri::command]
fn show(store: tauri::State<Shared>, item: String, n: usize) -> Result<(), String> {
    stepview::show(&store.get()?.model(&item, n)?)
}

/// Writes a list as a CSV file, where the user chose in the save dialog.
#[tauri::command]
fn export(store: tauri::State<Shared>, what: String, path: String) -> Result<(), String> {
    let text = store::export(&store.get()?.state()?, &what)?;
    // The mark at the start makes Excel read £ and × correctly.
    std::fs::write(&path, format!("\u{feff}{text}")).map_err(|e| format!("Can't write {path}: {e}"))
}

/// JOBVIEW_DB: another database, to try things out without touching the real one.
fn database() -> Result<PathBuf, String> {
    if let Some(file) = std::env::var_os("JOBVIEW_DB") {
        return Ok(file.into());
    }
    let dir = dirs::data_dir().ok_or("There is no folder for the data of apps.")?.join(IDENTIFIER);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make {}: {e}", dir.display()))?;
    let file = dir.join("jobview.db");
    // What was recorded when the app was called Jobcard.
    let old = dir.with_file_name("io.github.danielfoord.jobcard").join("jobcard.db");
    if !file.exists() && old.exists() {
        store::copy(&old, &file)?;
    }
    Ok(file)
}

/// Where backups go unless the user chose. JOBVIEW_BACKUP: another folder; without it, a database of JOBVIEW_DB has
/// none, so that trying things out can't end up among the real ones.
fn backup_folder() -> Option<PathBuf> {
    let given = std::env::var_os("JOBVIEW_BACKUP").map(PathBuf::from);
    given.or_else(|| if std::env::var_os("JOBVIEW_DB").is_some() { None } else { backup::usual() })
}

/// Before a newer version changes the database, a copy goes next to it, in `backups`.
fn before_update(app: &tauri::AppHandle, version: &str) -> Result<(), String> {
    app.state::<Arc<Backup>>().before_update(version)
}

/// Tells the page when another program has changed the database.
fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let version = || app.state::<Shared>().get().and_then(|s| s.version()).ok();
        let mut seen = version();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = version();
            if now.is_some() && now != seen {
                seen = now;
                let _ = app.emit("changed", ());
            }
        }
    });
}

/// `jobview mcp`: see mcp.rs.
pub fn serve_mcp() {
    let run = || {
        let file = database()?;
        let mut store = Store::open(&file)?;
        store.load(&project()?)?;
        let backup = Arc::new(Backup::new(file, backup_folder(), None));
        let watcher = backup.clone();
        std::thread::spawn(move || watcher.watch(|| ()));
        mcp::serve(&mut store, &backup)?;
        // What was recorded in the last second.
        backup.run();
        Ok::<(), String>(())
    };
    if let Err(e) = run() {
        eprintln!("jobview: {e}");
        std::process::exit(1);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            theme::init(app.handle());
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            app.manage(updates::Offer::default());
            let file = database()?;
            let log = log::Log::new(&file);
            let open = || {
                let (mut store, damaged) = backup::open(&file)?;
                store.load(&project()?)?;
                Ok::<_, String>((store, damaged))
            };
            let (store, damaged) = open().inspect_err(|e| log.write(&format!("Can't start. {e}")))?;
            app.manage(log);
            app.manage(Shared(Mutex::new(store)));
            watch(app.handle().clone());
            let backup = Arc::new(Backup::new(file, backup_folder(), damaged));
            app.manage(backup.clone());
            let app = app.handle().clone();
            std::thread::spawn(move || backup.watch(|| drop(app.emit("changed", ()))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load,
            change,
            history,
            log_error,
            show_log,
            preview,
            backup_state,
            back_up,
            claude_state,
            set_claude,
            repo_state,
            mesh,
            show,
            export,
            theme::set_theme,
            updates::about_updates,
            updates::set_auto_update,
            updates::check_update,
            updates::install_update
        ]);

    // The page carries out what is chosen.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::create).on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().0.as_str());
    });

    builder.run(tauri::generate_context!()).expect("can't start JobView");
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_data_is_where_tauri_keeps_it() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], super::IDENTIFIER);
    }
}

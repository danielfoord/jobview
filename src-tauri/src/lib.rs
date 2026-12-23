#[cfg(target_os = "macos")]
mod menu;
pub mod plan;
pub mod stepview;
pub mod store;
mod theme;

use std::sync::{Mutex, MutexGuard};
use store::{Change, State, Store};
#[cfg(target_os = "macos")]
use tauri::Emitter;
use tauri::Manager;

/// The CJ4 project as last read by `npm run snapshot`.
pub const PROJECT: &str = include_str!("../../projects/cj4/snapshot.json");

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            theme::init(app.handle());
            // JOBVIEW_DB: another database, to try things out without touching the real one.
            let file = match std::env::var_os("JOBVIEW_DB") {
                Some(file) => file.into(),
                None => {
                    let dir = app.path().app_data_dir()?;
                    std::fs::create_dir_all(&dir)?;
                    let file = dir.join("jobview.db");
                    // What was recorded when the app was called Jobcard.
                    let old = dir.with_file_name("io.github.danielfoord.jobcard").join("jobcard.db");
                    if !file.exists() && old.exists() {
                        store::copy(&old, &file)?;
                    }
                    file
                }
            };
            let mut store = Store::open(&file)?;
            store.load(&project()?)?;
            app.manage(Shared(Mutex::new(store)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load, change, mesh, show, export, theme::set_theme]);

    // The page carries out what is chosen.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::create).on_menu_event(|app, event| {
        let _ = app.emit("menu", event.id().0.as_str());
    });

    builder.run(tauri::generate_context!()).expect("can't start JobView");
}

pub mod plan;
pub mod store;

use std::sync::{Mutex, MutexGuard};
use store::{Change, State, Store};
use tauri::Manager;

/// The CJ4 project as last read by `npm run snapshot`.
pub const PROJECT: &str = include_str!("../../projects/cj4/snapshot.json");

pub fn project() -> Result<plan::Snapshot, String> {
    serde_json::from_str(PROJECT).map_err(|e| format!("snapshot.json: {e}"))
}

struct Shared(Mutex<Store>);

impl Shared {
    fn get(&self) -> Result<MutexGuard<'_, Store>, String> {
        self.0.lock().map_err(|_| "Jobcard hit an error. Restart it.".into())
    }
}

#[tauri::command]
fn load(store: tauri::State<Shared>) -> Result<State, String> {
    store.get()?.state()
}

#[tauri::command]
fn change(store: tauri::State<Shared>, change: Change) -> Result<State, String> {
    store.get()?.change(change)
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
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // JOBCARD_DB: another database, to try things out without touching the real one.
            let file = match std::env::var_os("JOBCARD_DB") {
                Some(file) => file.into(),
                None => {
                    let dir = app.path().app_data_dir()?;
                    std::fs::create_dir_all(&dir)?;
                    dir.join("jobcard.db")
                }
            };
            let mut store = Store::open(&file)?;
            store.load(&project()?)?;
            app.manage(Shared(Mutex::new(store)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load, change, export])
        .run(tauri::generate_context!())
        .expect("can't start Jobcard");
}

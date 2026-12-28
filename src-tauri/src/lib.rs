pub mod bambustudio;
pub mod boardview;
pub mod checks;
pub mod claude;
pub mod git;
mod guide;
pub mod import;
pub mod link;
pub mod log;
mod mcp;
#[cfg(target_os = "macos")]
mod menu;
mod process;
pub mod settings;
pub mod spreadsheets;
pub mod stepview;
pub mod store;
mod theme;
mod updates;

/// The files, states and rules, which StepView and BoardView read with too.
pub use jobview_project as project;

use project::{Change, State};
use serde::Serialize;
use settings::Settings;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use store::Store;
use tauri::{Emitter, Manager};

/// As in tauri.conf.json. Names the folder with the data.
const IDENTIFIER: &str = "io.github.danielfoord.jobview";

/// The project that is open, if one is.
struct Shared {
    store: Mutex<Option<Store>>,
    data: PathBuf,
}

const NONE_OPEN: &str = "No project is open.";

impl Shared {
    fn get(&self) -> Result<MutexGuard<'_, Option<Store>>, String> {
        self.store.lock().map_err(|_| "JobView hit an error. Restart it.".into())
    }

    fn with<T>(&self, what: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, String> {
        what(self.get()?.as_mut().ok_or(NONE_OPEN)?)
    }

    fn path(&self) -> Result<PathBuf, String> {
        self.with(|s| Ok(s.path().into()))
    }

    fn open(&self, store: Store) -> Result<(), String> {
        let name = store.state().map(|s| s.name).unwrap_or_default();
        let path = store.path().to_path_buf();
        *self.get()? = Some(store);
        Settings::change(&self.data, |s| s.open(path, name))
    }
}

/// For the start screen, or for a project whose files can't be read.
#[derive(Serialize)]
pub struct Start {
    pub project: Option<PathBuf>,
    /// Why the last project can't be opened.
    pub error: Option<String>,
    /// An older JobView's database is there.
    pub old: bool,
    /// The newest first.
    pub recent: Vec<settings::Recent>,
}

pub fn began(store: Option<&Store>, data: &Path) -> Start {
    let error = if store.is_none() { last_project(data).and_then(|p| open(&p, data).err()) } else { None };
    Start { project: store.map(|s| s.path().into()), error, old: import::database(data).is_some(), recent: Settings::read(data).recent }
}

#[tauri::command]
fn start(shared: tauri::State<Shared>) -> Result<Start, String> {
    eprintln!("[jobview] the window asks"); // scripts/smoke.mjs waits for this
    Ok(began(shared.get()?.as_ref(), &shared.data))
}

#[tauri::command]
fn load(shared: tauri::State<Shared>) -> Result<State, String> {
    let state = shared.with(|s| s.state())?;
    eprintln!("[jobview] sent the project"); // and for this
    Ok(state)
}

/// Opens the project in this folder, or in one above it, or the one beside a design.
#[tauri::command]
fn open_project(shared: tauri::State<Shared>, folder: PathBuf) -> Result<(), String> {
    shared.open(open(&folder, &shared.data)?)
}

pub fn open(folder: &Path, data: &Path) -> Result<Store, String> {
    Store::open(&project::near(folder).unwrap_or(folder.into()), data)
}

#[tauri::command]
fn new_project(shared: tauri::State<Shared>, folder: PathBuf, name: String, stages: Vec<String>) -> Result<(), String> {
    shared.open(Store::start(&folder, &shared.data, &name, &stages)?)
}

/// Empties the list of recent projects.
#[tauri::command]
fn forget_projects(shared: tauri::State<Shared>) -> Result<(), String> {
    Settings::change(&shared.data, Settings::forget)
}

/// Moves what an older JobView kept in its database into a new folder. That database stays as it is.
#[tauri::command]
async fn move_data(app: tauri::AppHandle, folder: PathBuf) -> Result<import::Report, String> {
    let work = move || {
        let shared = app.state::<Shared>();
        let database = import::database(&shared.data).ok_or("There is no database of an older JobView.")?;
        let (store, report) = import::import(&database, &folder, &shared.data)?;
        shared.open(store)?;
        Ok(report)
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// What the last link from another app asks for. None if there is none, or the page has it already.
#[tauri::command]
fn asked(asked: tauri::State<link::Asked>, shared: tauri::State<Shared>) -> Result<Option<link::Link>, String> {
    asked.take().map(|url| link::read(&url, shared.path().ok().as_deref())).transpose()
}

#[tauri::command]
fn change(shared: tauri::State<Shared>, change: Change) -> Result<State, String> {
    shared.with(|s| s.change(change))
}

/// What a change would do. Leaves everything as it is.
#[tauri::command]
fn preview(shared: tauri::State<Shared>, change: Change) -> Result<store::Done, String> {
    shared.with(|s| s.make(change, true))
}

/// The uncommitted files, and what wasn't pushed.
#[tauri::command]
async fn git_state(shared: tauri::State<'_, Shared>) -> Result<git::View, String> {
    let project = shared.path()?;
    tauri::async_runtime::spawn_blocking(move || git::view(&project)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn git_log(shared: tauri::State<'_, Shared>) -> Result<Vec<git::Commit>, String> {
    let project = shared.path()?;
    tauri::async_runtime::spawn_blocking(move || git::log(&project)).await.map_err(|e| e.to_string())?
}

/// One of `commit`, `push`, `init` and `remote`. `text`: the message, or the address.
#[tauri::command]
async fn git_do(shared: tauri::State<'_, Shared>, what: String, text: String) -> Result<(), String> {
    let project = shared.path()?;
    tauri::async_runtime::spawn_blocking(move || git_act(&project, &what, &text)).await.map_err(|e| e.to_string())?
}

pub fn git_act(project: &Path, what: &str, text: &str) -> Result<(), String> {
    match what {
        "commit" => git::commit(project, text),
        "push" => git::push(project),
        "init" => git::init(project),
        "remote" => git::add_remote(project, text),
        _ => Err("Git can't do that.".into()),
    }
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
async fn claude_state() -> Result<claude::View, String> {
    tauri::async_runtime::spawn_blocking(|| claude::Claude::find()?.view()).await.map_err(|e| e.to_string())?
}

/// Adds JobView to Claude Code, or takes it out.
#[tauri::command]
async fn set_claude(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || claude::Claude::find()?.set(on)).await.map_err(|e| e.to_string())?
}

/// The shapes in one of a part's model files, for `src/viewer.ts`.
#[tauri::command]
async fn mesh(shared: tauri::State<'_, Shared>, of: store::ModelOf) -> Result<tauri::ipc::Response, String> {
    let model = shared.with(|s| s.model(&of))?;
    let bytes = tauri::async_runtime::spawn_blocking(move || stepview::mesh(&model)).await.map_err(|e| format!("Can't read that file: {e}"))?;
    bytes.map(tauri::ipc::Response::new)
}

#[tauri::command]
fn show(shared: tauri::State<Shared>, of: store::ModelOf) -> Result<(), String> {
    stepview::show(&shared.with(|s| s.model(&of))?)
}

/// Opens a circuit board in BoardView.
#[tauri::command]
fn show_board(shared: tauri::State<Shared>, of: store::BoardOf) -> Result<(), String> {
    boardview::show(&shared.with(|s| s.board(&of))?)
}

/// Opens a print file in Bambu Studio.
#[tauri::command]
fn show_print(shared: tauri::State<Shared>, of: store::PrintOf) -> Result<(), String> {
    bambustudio::show(&shared.with(|s| s.print(&of))?)
}

/// Writes a list as a CSV file, where the user chose in the save dialog.
#[tauri::command]
fn export(shared: tauri::State<Shared>, what: String, path: String) -> Result<(), String> {
    let text = spreadsheets::export(&shared.with(|s| s.state())?, &what)?;
    // The mark at the start makes Excel read £ and × correctly.
    std::fs::write(&path, format!("\u{feff}{text}")).map_err(|e| format!("Can't write {path}: {e}"))
}

/// Where JobView keeps what is of this computer. JOBVIEW_DATA: another folder, to try things out without touching the
/// real one.
pub fn data() -> Result<PathBuf, String> {
    let dir = match std::env::var_os("JOBVIEW_DATA") {
        Some(dir) => dir.into(),
        None => dirs::data_dir().ok_or("There is no folder for the data of apps.")?.join(IDENTIFIER),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("Can't make {}: {e}", dir.display()))?;
    Ok(dir)
}

/// The project to begin with: JOBVIEW_PROJECT, or the one that was open last.
fn last_project(data: &Path) -> Option<PathBuf> {
    std::env::var_os("JOBVIEW_PROJECT").map(PathBuf::from).or_else(|| Settings::read(data).project)
}

/// Tells the page when another program has changed the project, or somebody by hand.
fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let version = || app.state::<Shared>().with(|s| Ok(s.version())).ok();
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
    let start = if std::env::var_os("JOBVIEW_PROJECT").is_some() { None } else { std::env::current_dir().ok() };
    let run = || mcp::serve(start, data()?);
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
        .manage(link::Asked::default())
        .setup(|app| {
            theme::init(app.handle());
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            app.manage(updates::Offer::default());
            let data = data()?;
            let log = log::Log::new(&data);
            // Without its folder, the start screen asks for another.
            let store = last_project(&data).and_then(|p| open(&p, &data).inspect_err(|e| log.write(e)).ok());
            app.manage(log);
            app.manage(Shared { store: Mutex::new(store), data });
            watch(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start,
            load,
            open_project,
            new_project,
            forget_projects,
            move_data,
            asked,
            change,
            git_state,
            git_log,
            git_do,
            log_error,
            show_log,
            preview,
            claude_state,
            set_claude,
            mesh,
            show,
            show_board,
            show_print,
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

    let app = builder.build(tauri::generate_context!()).expect("can't start JobView");
    app.run(|_app, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &_event {
            link::opened(_app, urls);
        }
    });
}

#[cfg(test)]
mod tests {
    /// The library can't ask StepView's loader: StepView reads with the library.
    #[test]
    fn a_model_is_what_the_loader_reads() {
        for name in ["a.step", "a.STP", "a.stl", "a.Obj", "a.3mf", "a.kicad_pcb", "a.toml", "step", "a.step.txt"] {
            let file = std::path::Path::new(name);
            assert_eq!(super::project::is_model(file), stepview_loader::is_model(file), "{name}");
        }
    }

    #[test]
    fn the_data_is_where_tauri_keeps_it() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], super::IDENTIFIER);
    }
}

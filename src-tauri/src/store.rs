//! Reads and changes a project in its folder. What it comes to, and which changes are allowed, is in the domain.
//!
//! Nothing is kept in memory. Each look reads the files, and each change reads them again behind a lock, so that the
//! window, `jobview mcp` and an editor can all be at work on the same project.

use crate::checks;
use crate::project::{self, Change, Changed, DesignEdit, Folder, Found, ModelView, Printer, Project, State, Test, World, state};
use kept::Earlier;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod kept;

type Res<T> = Result<T, String>;

pub struct Store {
    folder: Folder,
    /// Where JobView keeps what is of this computer: its settings and locks.
    data: PathBuf,
    /// The files of revisions, as the state was worked out last. Once one changes, so does what can start.
    revised: Mutex<Vec<PathBuf>>,
    /// What the tests of the change that is being made found, by what they were run on.
    tested: Mutex<HashMap<String, Vec<(Test, Found)>>>,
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

/// Which model the page wants to see.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ModelOf {
    Part {
        part: String,
        n: usize,
    },
    /// A file as it was in a revision of the part's design.
    Revision {
        part: String,
        revision: u32,
        file: String,
    },
}

/// What the page wants to see the circuit board of.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum BoardOf {
    Model { part: String, n: usize },
    Order { order: String },
}

/// What the page wants to print.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum PrintOf {
    Order { order: String },
    Model(ModelOf),
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

impl Store {
    /// `data`: the folder with what JobView keeps of its own.
    pub fn open(folder: &Path, data: &Path) -> Res<Self> {
        let folder = Folder(folder.into());
        if !folder.is_project() {
            return Err(format!("There is no {} in {}, so it isn't a JobView project.", project::MAIN, folder.0.display()));
        }
        Ok(Self { folder, data: data.into(), revised: Mutex::default(), tested: Mutex::default() })
    }

    /// A new project in a folder that is new or empty.
    pub fn create(folder: &Path, data: &Path, project: &Project) -> Res<Self> {
        Folder(folder.into()).create(project)?;
        Self::open(folder, data)
    }

    /// One with nothing in it yet but the thing that is to be made.
    pub fn start(folder: &Path, data: &Path, name: &str, stages: &[String]) -> Res<Self> {
        Self::create(folder, data, &Project::start(name, stages)?)
    }

    pub fn path(&self) -> &Path {
        &self.folder.0
    }

    /// Other once somebody, such as `jobview mcp` or an editor, has changed the project.
    pub fn version(&self) -> i64 {
        let revised = self.revised.lock().unwrap_or_else(|e| e.into_inner());
        let versions = revised.iter().map(|f| std::fs::metadata(f).map(|m| project::version(&m)).unwrap_or_default());
        project::digest(&versions.chain([self.folder.stamp().to_string()]).collect::<Vec<_>>().join("\n"))
    }

    pub fn state(&self) -> Res<State> {
        let project = self.folder.read()?.0;
        let files = project.designs.iter().filter_map(|d| d.revisions.last()).flat_map(|r| &r.files);
        *self.revised.lock().unwrap_or_else(|e| e.into_inner()) = files.map(|f| project::design(self.path()).join(&f.file)).collect();
        Ok(self.view(&project))
    }

    /// The project's own rules for its designs.
    pub fn rules(&self) -> Res<Option<String>> {
        self.folder.rules()
    }

    fn view(&self, project: &Project) -> State {
        state(project, self.path())
    }

    fn earlier(&self) -> Earlier {
        Earlier::of(&self.data, self.path())
    }

    /// The file of a part's model, by its place in the list, or one of a revision as it was.
    pub fn model(&self, of: &ModelOf) -> Res<ModelView> {
        let (part, n) = match of {
            ModelOf::Part { part, n } => (part, *n),
            ModelOf::Revision { part, revision, file } => {
                let project = self.folder.read()?.0;
                let revision = project.designs.iter().find(|d| d.part == *part).and_then(|d| d.revisions.iter().find(|r| r.number == *revision));
                let kept = revision.and_then(|r| r.files.iter().find(|f| f.file == *file)).ok_or("That revision has no such file.")?;
                return self.earlier().find(kept, project::design(self.path()));
            }
        };
        let state = self.state()?;
        let found = state.parts.into_iter().find(|i| i.part.key == *part).and_then(|i| i.models.into_iter().nth(n));
        found.filter(|m| m.path.is_some()).ok_or_else(|| "That model file isn't there.".into())
    }

    /// The KiCad file of a part's model, by its place in the list, or that of a works order.
    pub fn board(&self, of: &BoardOf) -> Res<String> {
        let state = self.state()?;
        let found = match of {
            BoardOf::Model { part, n } => state.parts.into_iter().find(|i| i.part.key == *part).and_then(|i| i.models.into_iter().nth(*n)).and_then(|m| m.board),
            BoardOf::Order { order } => state.orders.into_iter().find(|o| o.order.key == *order).and_then(|o| o.board),
        };
        found.ok_or_else(|| "That circuit board isn't there.".into())
    }

    /// The print file of a works order, or one of a part's models.
    pub fn print(&self, of: &PrintOf) -> Res<String> {
        let found = match of {
            PrintOf::Order { order } => self.state()?.orders.into_iter().find(|o| o.order.key == *order).and_then(|o| o.print),
            PrintOf::Model(of) => self.model(of)?.path.filter(|f| project::is_print(Path::new(f))),
        };
        found.ok_or_else(|| "That print file isn't there.".into())
    }

    /// The one way to write. All of it or nothing.
    pub fn change(&mut self, change: Change) -> Res<State> {
        self.make(change, false).map(|done| done.state)
    }

    /// As `change`, but tells what it did too. A preview is the same up to the end, and then leaves everything as it was.
    pub fn make(&mut self, change: Change, preview: bool) -> Res<Done> {
        let tests = |c: &DesignEdit| matches!(c, DesignEdit::AddRevision { .. } | DesignEdit::RunChecks {} | DesignEdit::ReportCheck { .. });
        if matches!(&change, Change::Design { changes, .. } if changes.iter().any(tests)) {
            // They can take longer than the window would wait for its turn, so they run before this one's.
            self.tested.get_mut().unwrap_or_else(|e| e.into_inner()).clear();
            self.folder.read()?.0.changed(change.clone(), self)?;
        }
        let _lock = if preview { None } else { Some(project::lock(&self.data, self.path())?) };
        let (was, texts) = self.folder.read()?;
        let Changed { project, mut state, says, doubts } = was.changed(change, self)?;
        if !preview {
            self.earlier().keep(&was, &project, project::design(self.path()))?;
            self.folder.write(&was, &project, &texts)?;
            state = self.state()?;
        }
        Ok(Done { state, says, doubts })
    }
}

impl World for Store {
    fn today(&self) -> String {
        today()
    }

    fn version_of(&self, file: &Path) -> Res<String> {
        let there = std::fs::File::open(file).and_then(|f| f.metadata()).map_err(|e| format!("Can't read {}: {e}", file.display()))?;
        if there.is_file() { Ok(project::version(&there)) } else { Err(format!("{} isn't a file.", file.display())) }
    }

    fn in_design(&self, file: &Path) -> Option<String> {
        project::in_design(self.path(), file)
    }

    fn digest_of(&self, file: &str) -> Res<String> {
        let path = project::design(self.path()).join(file);
        project::digest_of(&path, &self.version_of(&path)?).ok_or_else(|| format!("Can't read {file}."))
    }

    fn run(&self, tests: &[Test], files: &[String], printer: Option<&Printer>) -> Vec<(Test, Found)> {
        let design = project::design(self.path());
        let versions: Vec<_> = files.iter().map(|f| self.version_of(&design.join(f))).collect();
        let on = format!("{tests:?} {files:?} {versions:?} {printer:?}");
        let known = || self.tested.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = known().get(&on) {
            return found.clone();
        }
        let found = checks::run(tests, design, files, printer);
        known().insert(on, found.clone());
        found
    }

    fn names_in(&self, file: &str) -> Vec<String> {
        let path = project::design(self.path()).join(file);
        self.version_of(&path).ok().and_then(|v| project::names_in(&path, &v)).map(|all| all.to_vec()).unwrap_or_default()
    }

    fn state(&self, project: &Project) -> State {
        self.view(project)
    }
}

#[cfg(test)]
pub(crate) mod tests;

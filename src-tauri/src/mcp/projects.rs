//! Which project a call is about.

use super::Res;
use crate::project::{self, MAIN};
use crate::settings::{Settings, same};
use crate::store::Store;
use std::path::PathBuf;

const NONE: &str = "No JobView project was found. Start Claude Code in a project's folder or its repository, open the project once in JobView, name it with `project`, or set JOBVIEW_PROJECT to its folder.";

pub struct Projects {
    /// Where Claude Code was started. None if JOBVIEW_PROJECT says which project it is.
    start: Option<PathBuf>,
    data: PathBuf,
    /// The one for calls that name none.
    usual: Option<Usual>,
    /// Those that a call was about. They are kept, since each knows which files it has tested.
    open: Vec<Store>,
}

/// The project for a call.
pub struct About<'a> {
    pub store: &'a mut Store,
    /// Nobody named it, and it isn't where Claude Code was started. It can be read, but not changed.
    pub guessed: bool,
    /// What the caller has to know about the choice.
    pub note: Option<String>,
}

#[derive(Clone)]
struct Usual {
    folder: PathBuf,
    /// Nothing is where Claude Code was started, so it is only the one that JobView opened last.
    guessed: bool,
}

impl Projects {
    pub fn new(start: Option<PathBuf>, data: PathBuf) -> Self {
        Self { start, data, usual: None, open: vec![] }
    }

    /// `asked`: the project's folder or its name.
    pub fn of(&mut self, asked: Option<&str>) -> Res<About<'_>> {
        let (Usual { folder, guessed }, note) = match asked {
            Some(asked) => (Usual { folder: self.named(asked)?, guessed: false }, None),
            None => self.usual()?,
        };
        let at = match self.open.iter().position(|s| same(s.path(), &folder)) {
            Some(at) => at,
            None => {
                self.open.push(Store::open(&folder, &self.data)?);
                self.open.len() - 1
            }
        };
        Ok(About { store: &mut self.open[at], guessed, note })
    }

    /// Looks each time: the project can be made while Claude Code runs. One that was found stays, even if it is gone:
    /// another one would get what was meant for it.
    fn usual(&mut self) -> Res<(Usual, Option<String>)> {
        let here = self.start.as_deref().and_then(project::near).map(|folder| Usual { folder, guessed: false });
        let before = self.usual.take();
        let last = || {
            let folder = crate::last_project(&self.data)?;
            Some(Usual { folder: project::near(&folder).unwrap_or(folder), guessed: self.start.is_some() })
        };
        let now = here.or_else(|| before.clone()).or_else(last).ok_or(NONE)?;
        self.usual = Some(now.clone());
        let folder = now.folder.display();
        let note = match before {
            _ if now.guessed => Some(format!(
                "This is about the project in {folder}, only because JobView opened it last: where Claude Code was started there is none, or more than one. It can be read, but not changed until `project` names it. Name it only if the user has said that they mean this project. If they haven't, stop and ask them which one it is, also if this is the only one there is: they may want a new one."
            )),
            Some(before) if !same(&before.folder, &now.folder) => Some(format!(
                "This is about the project in {folder}, which is now there where Claude Code was started. Calls before this one were about {}, unless they named another.",
                before.folder.display()
            )),
            _ => None,
        };
        Ok((now, note))
    }

    /// Only the very folder. One above it or beside it may be another project than the one that is meant.
    fn named(&self, asked: &str) -> Res<PathBuf> {
        let recent = Settings::read(&self.data).recent;
        let list = |all: &[&crate::settings::Recent]| all.iter().map(|r| format!("{} in {}", r.name, r.path.display())).collect::<Vec<_>>().join(", ");
        let known: Vec<_> = recent.iter().filter(|r| !r.name.is_empty()).collect();
        let called: Vec<_> = known.iter().filter(|r| r.name.to_lowercase() == asked.trim().to_lowercase()).copied().collect();
        match called[..] {
            [one] => return Ok(one.path.clone()),
            [] => {}
            _ => return Err(format!("Which one: {}? Give its folder.", list(&called))),
        }
        if let Ok(folder) = std::path::absolute(asked)
            && folder.join(MAIN).is_file()
        {
            return Ok(folder);
        }
        let known = if known.is_empty() { String::new() } else { format!(" JobView opened these last: {}.", list(&known)) };
        Err(format!("There is no project {asked}. Give the folder that its {MAIN} is in.{known}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::folder;
    use std::path::Path;

    fn make(at: &Path, data: &Path, name: &str) -> PathBuf {
        Store::start(at, data, name, &["Build".into()]).unwrap();
        at.into()
    }

    fn opened(data: &Path, project: &Path, name: &str) {
        Settings::change(data, |s| s.open(project.into(), name.into())).unwrap();
    }

    fn about(all: &mut Projects, asked: Option<&str>) -> Res<(PathBuf, String)> {
        all.of(asked).map(|a| (a.store.path().into(), a.note.unwrap_or_default()))
    }

    #[test]
    fn a_project_that_was_found_stays_until_a_nearer_one_is_there() {
        let dir = folder("mcp-found");
        let data = dir.join("data");
        let design = dir.join("design");
        std::fs::create_dir_all(design.join(".git")).unwrap();
        let mut all = Projects::new(Some(design.clone()), data.clone());
        assert_eq!(about(&mut all, None).unwrap_err(), NONE);

        let desk = make(&dir.join("desk"), &data, "Desk");
        opened(&data, &desk, "Desk");
        let (path, note) = about(&mut all, None).unwrap();
        assert!(path == desk && note.contains("JobView opened it last"), "{note}");
        // What the window opens in the meantime changes nothing here.
        opened(&data, &make(&dir.join("shelf"), &data, "Shelf"), "Shelf");
        assert_eq!(about(&mut all, None).unwrap().0, desk);

        let shed = make(&design.join("shed"), &data, "Shed");
        let (path, note) = about(&mut all, None).unwrap();
        assert!(path == shed && note.contains(&desk.display().to_string()), "{note}");
        assert_eq!(about(&mut all, None).unwrap(), (shed.clone(), String::new()), "said once");

        // With a second one in the repository it can't be told any more which is meant, and nor can it once the first is gone.
        make(&design.join("barn"), &data, "Barn");
        assert_eq!(about(&mut all, None).unwrap(), (shed.clone(), String::new()));
        std::fs::remove_dir_all(design.join("barn")).unwrap();
        std::fs::remove_dir_all(&shed).unwrap();
        let gone = all.of(None).unwrap().store;
        assert!(gone.path() == shed && gone.state().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_call_can_name_another_project() {
        let dir = folder("mcp-named");
        let data = dir.join("data");
        let [desk, shed, other] = [("desk", "Desk"), ("shed", "Garden shed"), ("other", "Garden shed")].map(|(at, name)| make(&dir.join(at), &data, name));
        let mut all = Projects::new(Some(desk.clone()), data.clone());
        let e = about(&mut all, Some("Garden shed")).unwrap_err();
        assert!(e.starts_with("There is no project Garden shed.") && !e.contains("opened"), "{e}");

        opened(&data, &shed, "Garden shed");
        for asked in ["Garden shed", "garden SHED ", shed.to_str().unwrap()] {
            assert_eq!(about(&mut all, Some(asked)).unwrap(), (shed.clone(), String::new()), "{asked}");
        }
        assert_eq!(about(&mut all, None).unwrap().0, desk, "only for that call");
        assert_eq!(all.open.len(), 2, "each is opened once");

        // A folder in it isn't it: something else may be meant.
        std::fs::create_dir(shed.join("new")).unwrap();
        let e = about(&mut all, Some(shed.join("new").to_str().unwrap())).unwrap_err();
        assert!(e.contains(&format!("Garden shed in {}", shed.display())), "{e}");
        opened(&data, &other, "Garden shed");
        assert!(about(&mut all, Some("Garden shed")).unwrap_err().starts_with("Which one: "));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

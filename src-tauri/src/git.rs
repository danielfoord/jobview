//! The project's own history: git's. Uncommitted files, Commit, Push and the log, with the installed git and whatever
//! signs it in.
//!
//! Only JobView's own files are ever looked at or committed. Nothing is forced, reset, merged or cleaned up.

use crate::project::is_own;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

mod run;
use run::{Git, without_password};

type Res<T> = Result<T, String>;

/// How long the user's hooks and signing, and a server, may take.
const COMMIT: u64 = 60;
const PUSH: u64 = 120;
const NO_GIT: &str = "Git isn't installed on this computer.";

#[derive(Debug, Default, Serialize)]
pub struct View {
    /// False if there is no git on this computer.
    pub git: bool,
    /// The project is in a repository.
    pub repository: bool,
    /// None if a commit is checked out and no branch.
    pub branch: Option<String>,
    /// The address that is pushed to, without a password.
    pub remote: Option<String>,
    /// JobView's files that differ from the last commit.
    pub changed: Vec<Changed>,
    /// JobView's files that the repository is told to ignore, so they are never committed.
    pub ignored: Vec<String>,
    /// Commits that weren't pushed.
    pub unpushed: usize,
    /// Those of them that have nothing of JobView's. A push sends the whole branch, so these go along.
    pub others: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Changed {
    pub file: String,
    pub how: &'static str,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Commit {
    pub id: String,
    pub on: String,
    pub by: String,
    pub subject: String,
    pub pushed: bool,
}

struct Place {
    remote: String,
    /// `refs/heads/main`, on the server.
    to: String,
    /// Pushed before, so that git knows what is new.
    known: bool,
}

fn git(project: &Path) -> Res<Git> {
    Git::of(project).ok_or(NO_GIT.into())
}

fn in_repository(git: &Git) -> bool {
    git.ask(&["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")
}

fn branch(git: &Git) -> Option<String> {
    git.ask(&["symbolic-ref", "--short", "-q", "HEAD"])
}

/// Where the branch goes: where it went before, or else `origin`, or the only remote there is.
fn place(git: &Git, branch: &str) -> Option<Place> {
    let set = |what: &str| git.ask(&["config", "--get", &format!("branch.{branch}.{what}")]);
    let known = git.ask(&["rev-parse", "--verify", "-q", "@{upstream}"]).is_some();
    if let (Some(remote), Some(to)) = (set("remote"), set("merge")) {
        return Some(Place { remote, to, known });
    }
    let remotes = git.ask(&["remote"])?;
    let all: Vec<_> = remotes.lines().collect();
    let remote = all.iter().find(|r| **r == "origin").or(if all.len() == 1 { all.first() } else { None })?;
    Some(Place { remote: remote.to_string(), to: format!("refs/heads/{branch}"), known: false })
}

/// The commits that no server is known to have. A new branch in a repository with others only has its own.
fn unpushed(git: &Git) -> &'static [&'static str] {
    if git.ask(&["rev-parse", "--verify", "-q", "@{upstream}"]).is_some() { &["@{upstream}..HEAD"] } else { &["HEAD", "--not", "--remotes"] }
}

/// JobView's own files, for git to look at only those.
const OWN: [&str; 6] = ["jobview.toml", "parts.toml", "purchases.toml", "orders", "designs", "models"];

pub fn view(project: &Path) -> View {
    let Some(git) = Git::of(project) else { return View::default() };
    let mut view = View { git: true, ..Default::default() };
    if !in_repository(&git) {
        return view;
    }
    view.repository = true;
    view.branch = branch(&git);
    let place = view.branch.as_ref().and_then(|b| place(&git, b));
    view.remote = place.and_then(|p| git.ask(&["remote", "get-url", &p.remote])).map(|url| without_password(&url));
    let count = |paths: &[&str]| git.ask(&[&["rev-list", "--count"], unpushed(&git), &["--"], paths].concat()).and_then(|n| n.parse().ok()).unwrap_or(0);
    view.unpushed = count(&[]);
    view.others = view.unpushed.saturating_sub(count(&OWN));
    let (changed, ignored) = files(&git).unwrap_or_default();
    (view.changed, view.ignored) = (changed, ignored);
    view
}

/// Of JobView's own files, those that differ from the last commit, and those that are ignored.
fn files(git: &Git) -> Res<(Vec<Changed>, Vec<String>)> {
    let prefix = git.ask(&["rev-parse", "--show-prefix"]).unwrap_or_default();
    let all = git.run(&["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", "--ignored=matching", "--", "."], 20)?;
    let (mut changed, mut ignored) = (vec![], vec![]);
    for entry in all.split('\0').filter(|e| e.len() > 3) {
        let (Some(how), Some(path)) = (entry.get(..2), entry.get(3..).and_then(|p| p.strip_prefix(prefix.as_str()))) else { continue };
        // A folder that is ignored is said as a whole.
        if how == "!!" && (is_own(path) || matches!(path, "orders/" | "designs/" | "models/")) {
            ignored.push(path.into());
        } else if how != "!!" && is_own(path) {
            let how = match how {
                "??" => "new",
                "UU" | "AA" | "DD" | "AU" | "UA" | "DU" | "UD" => "to be merged",
                h if h.contains('D') => "removed",
                h if h.contains('A') => "new",
                _ => "changed",
            };
            changed.push(Changed { file: path.into(), how });
        }
    }
    Ok((changed, ignored))
}

/// Commits JobView's files that have changed, and nothing else that is there, staged or not.
pub fn commit(project: &Path, message: &str) -> Res<()> {
    let git = git(project)?;
    let message = message.trim();
    if message.is_empty() {
        return Err("Say in a few words what changed.".into());
    }
    let (changed, _) = files(&git)?;
    if changed.is_empty() {
        return Err("There is nothing to commit.".into());
    }
    let paths: Vec<&str> = changed.iter().map(|c| c.file.as_str()).collect();
    // A new file has to be known to git before it can be committed by name.
    git.act(&[&["add", "--"], &paths[..]].concat(), COMMIT)?;
    git.act(&[&["commit", "--quiet", "--only", "-m", message, "--"], &paths[..]].concat(), COMMIT)
}

pub fn push(project: &Path) -> Res<()> {
    let git = git(project)?;
    let branch = branch(&git).ok_or("No branch is checked out in this repository, so there is nothing to push to.")?;
    let place = place(&git, &branch).ok_or("There is no remote to push to yet. Add its address first.")?;
    let what = format!("HEAD:{}", place.to);
    let first: &[&str] = if place.known { &[] } else { &["--set-upstream"] };
    // Without a + and without --force: a server that has other commits refuses.
    git.act(&[&["push", "--quiet"], first, &["--", &place.remote, &what]].concat(), PUSH)
}

/// The commits that changed JobView's files, the newest first.
pub fn log(project: &Path) -> Res<Vec<Commit>> {
    let git = git(project)?;
    if git.ask(&["rev-parse", "--verify", "-q", "HEAD"]).is_none() {
        return Ok(vec![]);
    }
    let new: HashSet<String> = git.ask(&[&["rev-list", "-n", "1000"], unpushed(&git), &["--"]].concat()).unwrap_or_default().lines().map(String::from).collect();
    let form = ["log", "-n", "200", "--no-show-signature", "--date=format:%Y-%m-%d %H:%M", "--format=%H%x09%cd%x09%an%x09%s", "--"];
    let all = git.run(&[&form[..], &OWN].concat(), 20)?;

    let commit = |line: &str| {
        let mut parts = line.splitn(4, '\t').map(String::from);
        let id = parts.next()?;
        Some(Commit { pushed: !new.contains(&id), id: id[..9.min(id.len())].into(), on: parts.next()?, by: parts.next()?, subject: parts.next()? })
    };
    Ok(all.lines().filter_map(commit).collect())
}

/// Makes the project's folder a repository. Not inside another one.
pub fn init(project: &Path) -> Res<()> {
    let git = git(project)?;
    if in_repository(&git) { Err("The project is in a repository already.".into()) } else { git.act(&["init", "--quiet"], 20) }
}

/// Where to push to, if there is nowhere yet: any address that git understands.
pub fn add_remote(project: &Path, url: &str) -> Res<()> {
    let url = url.trim();
    // `ext::` and the like would start a program.
    if url.is_empty() || url.starts_with('-') || url.contains("::") || url.contains(char::is_control) {
        return Err("That isn't the address of a repository.".into());
    }
    let git = git(project)?;
    if git.ask(&["remote"]).is_some() {
        return Err("There is a remote already.".into());
    }
    git.act(&["remote", "add", "--", "origin", url], 20)
}

#[cfg(test)]
mod tests {
    use super::run::tests::git as run;
    use super::*;
    use crate::store::tests::{Kept, plan, store};

    /// A project in a repository whose own settings do for a commit.
    fn project() -> Kept {
        let s = store(&plan());
        init(s.path()).unwrap();
        run(s.path(), &["symbolic-ref", "HEAD", "refs/heads/main"]);
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", ".git/hooks"), ("core.excludesFile", "")] {
            run(s.path(), &["config", key, value]);
        }
        s
    }

    fn put(s: &Kept, name: &str, text: &str) {
        let file = s.path().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    #[test]
    fn only_its_own_files_are_committed() {
        let s = project();
        let first = view(s.path());
        assert_eq!((first.repository, first.changed.len(), first.unpushed, first.remote), (true, 4, 0, None));
        assert!(first.changed.iter().all(|c| c.how == "new"));
        assert!(log(s.path()).unwrap().is_empty());
        for (name, text) in [("notes.txt", "staged"), ("orders/plan.md", "staged too"), ("models/lid/lid.stl", "x"), ("models/lid/read me", "no model")] {
            put(&s, name, text);
        }
        run(s.path(), &["add", "notes.txt", "orders/plan.md"]);
        assert!(commit(s.path(), " ").unwrap_err().contains("what changed"));
        commit(s.path(), "-m it's \"the first\"").unwrap();
        assert_eq!(run(s.path(), &["show", "--format=", "--name-only", "HEAD"]).lines().count(), 5);
        assert_eq!(run(s.path(), &["diff", "--cached", "--name-only"]), "notes.txt\norders/plan.md", "still staged, and not committed");
        assert!(run(s.path(), &["status", "--porcelain"]).contains("?? \"models/lid/read me\""));
        assert!(commit(s.path(), "Again").unwrap_err().contains("nothing to commit"));

        // One staged half-way, one changed, one gone.
        put(&s, "purchases.toml", "");
        run(s.path(), &["add", "purchases.toml"]);
        put(&s, "purchases.toml", "purchases = []\n");
        std::fs::remove_file(s.path().join("models/lid/lid.stl")).unwrap();
        let now = view(s.path()).changed;
        assert_eq!(now.iter().map(|c| (c.file.as_str(), c.how)).collect::<Vec<_>>(), [("models/lid/lid.stl", "removed"), ("purchases.toml", "new")]);
        commit(s.path(), "Second").unwrap();
        assert_eq!(run(s.path(), &["show", "HEAD:purchases.toml"]), "purchases = []");
        let all = log(s.path()).unwrap();
        assert_eq!(all.iter().map(|c| (c.subject.as_str(), c.by.as_str(), c.pushed)).collect::<Vec<_>>(), [("Second", "Test", false), ("-m it's \"the first\"", "Test", false)]);
        assert_eq!(view(s.path()).unpushed, 2);
    }

    #[test]
    fn a_push_that_is_refused_says_why_and_forces_nothing() {
        let s = project();
        let root = s.path().parent().unwrap().to_path_buf();
        run(&root, &["init", "-q", "--bare", "-b", "main", "server.git"]);
        assert!(push(s.path()).unwrap_err().contains("no remote"));
        commit(s.path(), "First").unwrap();
        for bad in ["", "-x", "ext::sh -c x", "a\nb"] {
            assert!(add_remote(s.path(), bad).is_err(), "{bad}");
        }
        add_remote(s.path(), root.join("server.git").to_str().unwrap()).unwrap();
        assert!(add_remote(s.path(), "elsewhere").is_err());
        push(s.path()).unwrap();
        assert_eq!((view(s.path()).unpushed, log(s.path()).unwrap()[0].pushed), (0, true));

        // Somebody else was first.
        run(&root, &["clone", "-q", "server.git", "other"]);
        run(&root.join("other"), &["commit", "-q", "--allow-empty", "-m", "Theirs"]);
        run(&root.join("other"), &["push", "-q", "origin", "HEAD:main"]);
        let theirs = run(&root.join("server.git"), &["rev-parse", "main"]);
        put(&s, "purchases.toml", "");
        commit(s.path(), "Mine").unwrap();
        let e = push(s.path()).unwrap_err();
        assert!(e.contains("rejected") && e.contains("fetch first"), "{e}");
        assert_eq!(run(&root.join("server.git"), &["rev-parse", "main"]), theirs);
        assert_eq!(view(s.path()).unpushed, 1);
    }

    #[test]
    fn a_hook_that_refuses_is_heard_and_a_part_of_a_repository_is_enough() {
        let s = store(&plan());
        let root = s.path().parent().unwrap().to_path_buf();
        assert!(!view(s.path()).repository);
        run(&root, &["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", ".git/hooks")] {
            run(&root, &["config", key, value]);
        }
        assert!(init(s.path()).is_err(), "it is in one");
        std::fs::write(root.join("jobview.toml"), "of another project").unwrap();
        std::fs::write(root.join(".gitignore"), "models/\n").unwrap();
        put(&s, "models/lid/lid.stl", "x");
        let now = view(s.path());
        assert_eq!((now.changed.len(), &now.ignored[..]), (4, &["models/".to_string()][..]));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let hook = root.join(".git/hooks/pre-commit");
            std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
            std::fs::write(&hook, "#!/bin/sh\necho 'Not on a Friday' >&2\nexit 1\n").unwrap();
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(commit(s.path(), "First").unwrap_err().contains("Not on a Friday"));
            std::fs::remove_file(hook).unwrap();
        }
        commit(s.path(), "First").unwrap();
        assert_eq!(run(&root, &["show", "--format=", "--name-only", "HEAD"]).lines().filter(|l| l.starts_with("project/")).count(), 4);
        assert!(run(&root, &["status", "--porcelain"]).contains("?? jobview.toml"));
    }

    #[test]
    fn beside_a_design_it_says_what_else_a_push_sends() {
        let s = store(&plan());
        let root = s.path().parent().unwrap().to_path_buf();
        run(&root, &["init", "-q", "--bare", "-b", "main", "server.git"]);
        run(&root, &["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", ".git/hooks")] {
            run(&root, &["config", key, value]);
        }
        let other = |subject: &str| run(&root, &["commit", "-q", "--allow-empty", "-m", subject]);
        other("A frame");
        run(&root, &["remote", "add", "origin", root.join("server.git").to_str().unwrap()]);
        run(&root, &["push", "-q", "-u", "origin", "main"]);
        run(&root, &["switch", "-q", "-c", "workshop"]);
        assert_eq!((view(s.path()).unpushed, view(s.path()).others), (0, 0), "a new branch has nothing of its own yet");
        commit(s.path(), "The list").unwrap();
        other("A longer frame");
        let now = view(s.path());
        assert_eq!((now.branch.as_deref(), now.unpushed, now.others), (Some("workshop"), 2, 1));
        assert_eq!(log(s.path()).unwrap().iter().map(|c| (c.subject.as_str(), c.pushed)).collect::<Vec<_>>(), [("The list", false)], "only JobView's own");
        push(s.path()).unwrap();
        let now = view(s.path());
        assert_eq!((now.unpushed, now.others, log(s.path()).unwrap()[0].pushed), (0, 0, true));
    }
}

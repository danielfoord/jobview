//! The project's repository: what has changed there since the list was made from it.
//!
//! The folder is one the user works in, so nothing of theirs is touched: no file, no branch, not even `origin/main`.
//! What is fetched goes to a ref of JobView's own. Signing in is left to git, which may not ask for anything.

use crate::process::{add_path, finish};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

type Res<T> = Result<T, String>;

const OWN: &str = "refs/jobview/head";
/// So many commits are sent. The count has them all.
const MOST: &str = "50";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    #[default]
    NoFolder,
    /// This computer has no git.
    NoGit,
    /// Just a folder.
    NotGit,
    /// It has no `origin`.
    Local,
    Connected,
}

#[derive(Debug, Default, Serialize)]
pub struct View {
    pub state: Stand,
    pub folder: Option<String>,
    /// `owner/name`, if it is on GitHub.
    pub repo: Option<String>,
    /// Checked out in the folder. Nothing if that is a commit without a branch.
    pub branch: Option<String>,
    /// How many commits the server has that the folder doesn't.
    pub behind: usize,
    /// How many there are since the plan. Nothing if the plan's commit isn't in this repository.
    pub newer: Option<usize>,
    /// Those, the newest first.
    pub commits: Vec<Commit>,
    /// Why the server couldn't be asked.
    pub error: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Commit {
    pub id: String,
    pub on: String,
    pub subject: String,
}

/// `plan`: the commit that the list was made from. `look`: whether to ask the server first.
pub fn view(folder: Option<&str>, plan: &str, look: bool) -> View {
    let Some(folder) = folder else { return View::default() };
    let mut view = View { folder: Some(folder.into()), ..View::default() };
    let Some(program) = program() else { return View { state: Stand::NoGit, ..view } };
    let git = Git { program, folder: folder.into() };
    if git.ask(&["rev-parse", "--git-dir"]).is_none() {
        return View { state: Stand::NotGit, ..view };
    }
    let origin = git.ask(&["remote", "get-url", "origin"]);
    view.state = if origin.is_some() { Stand::Connected } else { Stand::Local };
    view.repo = origin.as_deref().and_then(on_github);
    view.branch = git.ask(&["symbolic-ref", "--short", "-q", "HEAD"]);
    if look && origin.is_some() {
        view.error = git.fetch().err();
    }
    let tip = git.tip();
    view.behind = git.count(&format!("HEAD..{tip}")).unwrap_or(0);
    // `2da8d1303, with changes`
    let plan = plan.split(',').next().unwrap_or_default();
    if plan.len() >= 7 && plan.bytes().all(|b| b.is_ascii_hexdigit()) {
        let since = format!("{plan}..{tip}");
        view.newer = git.count(&since);
        let commits = git.ask(&["log", "-n", MOST, "--no-show-signature", "--date=short", "--format=%h%x09%cd%x09%s", &since, "--"]);
        view.commits = commits.unwrap_or_default().lines().filter_map(commit).collect();
    }
    view
}

fn commit(line: &str) -> Option<Commit> {
    let mut parts = line.splitn(3, '\t').map(String::from);
    Some(Commit { id: parts.next()?, on: parts.next()?, subject: parts.next()? })
}

/// `owner/name` from the address of a remote, and nothing else of it: it can have a password in it.
fn on_github(url: &str) -> Option<String> {
    let rest = url.strip_prefix("git@github.com:").or_else(|| {
        let (scheme, rest) = url.split_once("://")?;
        let (host, path) = rest.split_once('/')?;
        let host = host.rsplit('@').next()?;
        (matches!(scheme, "https" | "http" | "ssh" | "git") && host.eq_ignore_ascii_case("github.com")).then_some(path)
    })?;
    let rest = rest.trim_end_matches('/');
    let (owner, name) = rest.strip_suffix(".git").unwrap_or(rest).split_once('/')?;
    let plain = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    (plain(owner) && plain(name)).then(|| format!("{owner}/{name}"))
}

struct Git {
    program: PathBuf,
    folder: PathBuf,
}

impl Git {
    fn run(&self, args: &[&str], limit: u64) -> Res<String> {
        let mut command = Command::new(&self.program);
        // Nothing that the repository would have git start on the way.
        command.args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-C"]).arg(&self.folder).args(args);
        command.env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C");
        // It fails rather than ask for a password.
        command.env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "").env("SSH_ASKPASS", "").env("GCM_INTERACTIVE", "never");
        add_path(&mut command, None);
        let out = finish(command, Duration::from_secs(limit))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let line = said.lines().find(|l| l.starts_with("fatal:") || l.starts_with("error:")).or_else(|| said.lines().next()).unwrap_or("it failed");
        Err(format!("Git says: {}", without_password(line)))
    }

    fn ask(&self, args: &[&str]) -> Option<String> {
        self.run(args, 10).ok().filter(|t| !t.is_empty())
    }

    fn count(&self, range: &str) -> Option<usize> {
        self.ask(&["rev-list", "--count", range, "--"])?.parse().ok()
    }

    /// The server's main branch, to [`OWN`]. Without `--refmap` it would move `origin/main` as well.
    fn fetch(&self) -> Res<()> {
        let to = format!("+HEAD:{OWN}");
        let quiet = ["--quiet", "--no-tags", "--no-prune", "--no-write-fetch-head", "--no-auto-maintenance", "--no-recurse-submodules"];
        self.run(&[&["fetch"], &quiet[..], &["--refmap=", "origin", &to]].concat(), 120).map(drop)
    }

    /// The newest that is known of the server's main branch. The user may have fetched later than JobView.
    fn tip(&self) -> &'static str {
        const THEIRS: &str = "refs/remotes/origin/HEAD";
        let is = |r: &str| self.ask(&["rev-parse", "--verify", "--quiet", r]).is_some();
        match (is(OWN), is(THEIRS)) {
            (true, true) if self.run(&["merge-base", "--is-ancestor", OWN, THEIRS], 10).is_ok() => THEIRS,
            (true, _) => OWN,
            (false, true) => THEIRS,
            (false, false) => "HEAD",
        }
    }
}

/// `https://name:password@host` as `https://host`.
fn without_password(text: &str) -> String {
    let mut parts = text.split("://");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |all, part| {
        let host = part.find(['/', ' ', '\'']).unwrap_or(part.len());
        let from = part[..host].rfind('@').map_or(0, |at| at + 1);
        format!("{all}://{}", &part[from..])
    })
}

fn program() -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let mut folders: Vec<PathBuf> = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from).into();
    folders.extend(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default());
    folders.extend(std::env::var_os("ProgramFiles").map(|d| PathBuf::from(d).join("Git/cmd")));
    let found = folders.iter().filter(|f| f.is_absolute()).map(|f| f.join(name)).find(|f| f.is_file())?;
    // Without Apple's tools, theirs only opens a window that offers to install them.
    let apples = cfg!(target_os = "macos") && found == Path::new("/usr/bin/git");
    let tools = || {
        let mut command = Command::new("/usr/bin/xcode-select");
        command.arg("-p");
        finish(command, Duration::from_secs(5)).is_ok_and(|o| o.status.success())
    };
    (!apples || tools()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::folder;

    /// The user's own settings, such as signing, stay out of it.
    fn git(dir: &Path, args: &[&str]) -> String {
        let mut command = Command::new(program().unwrap());
        command.arg("-C").arg(dir).args(["-c", "user.name=Test", "-c", "user.email=test@example.com"]).args(args);
        let out = command.env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" }).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().into()
    }

    fn commit(dir: &Path, subject: &str) -> String {
        git(dir, &["commit", "-q", "--allow-empty", "-m", subject]);
        git(dir, &["rev-parse", "--short=9", "HEAD"])
    }

    /// A server with one commit, someone else's clone, and the user's.
    fn project(name: &str) -> (PathBuf, PathBuf, PathBuf, String) {
        let root = folder(name);
        let (server, other, own) = (root.join("server.git"), root.join("other"), root.join("own"));
        git(&root, &["init", "-q", "--bare", "-b", "main", "server.git"]);
        git(&root, &["init", "-q", "-b", "main", "other"]);
        let first = commit(&other, "first");
        git(&other, &["remote", "add", "origin", server.to_str().unwrap()]);
        git(&other, &["push", "-q", "-u", "origin", "main"]);
        git(&root, &["clone", "-q", "server.git", "own"]);
        (root, other, own, first)
    }

    fn all(dir: &Path) -> (String, String, String) {
        let refs = git(dir, &["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads", "refs/remotes", "refs/tags"]);
        (refs, git(dir, &["status", "--porcelain=v2", "--branch"]), std::fs::read_to_string(dir.join(".git/HEAD")).unwrap())
    }

    #[test]
    fn new_commits_are_seen_and_nothing_of_the_user_moves() {
        let (root, other, own, first) = project("repo-new");
        std::fs::write(own.join("unsaved"), "mine").unwrap();
        git(&own, &["switch", "-q", "-c", "work"]);
        let before = all(&own);
        commit(&other, "second");
        commit(&other, "third\ttab");
        git(&other, &["tag", "v1"]);
        git(&other, &["push", "-q", "--tags", "origin", "main"]);

        let folder = own.to_str();
        assert_eq!(view(folder, &first, false).newer, Some(0));
        let now = view(folder, &format!("{first}, with changes"), true);
        assert_eq!((now.state, now.error, now.newer, now.behind, now.branch.as_deref()), (Stand::Connected, None, Some(2), 2, Some("work")));
        assert_eq!(now.commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["third\ttab", "second"]);
        assert_eq!(all(&own), before);
        assert!(!own.join(".git/FETCH_HEAD").exists());

        // The user pulls later than JobView looked.
        commit(&other, "fourth");
        git(&other, &["push", "-q", "origin", "main"]);
        git(&own, &["fetch", "-q"]);
        assert_eq!(view(folder, &first, false).newer, Some(3));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_server_that_is_gone_is_said_and_the_rest_still_shows() {
        let (root, _, own, first) = project("repo-gone");
        commit(&own, "mine");
        git(&own, &["remote", "set-url", "origin", root.join("nowhere").to_str().unwrap()]);
        let now = view(own.to_str(), &first, true);
        assert!(now.error.as_ref().unwrap().starts_with("Git says: fatal:"), "{:?}", now.error);
        assert_eq!((now.state, now.newer, now.behind), (Stand::Connected, Some(0), 0));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_folder_without_a_repository_or_a_server_is_fine() {
        assert_eq!(view(None, "", true).state, Stand::NoFolder);
        let root = folder("repo-plain");
        // Not one that the folder happens to be in.
        std::fs::write(root.join(".git"), "gitdir: nowhere").unwrap();
        assert_eq!(view(root.to_str(), "", true).state, Stand::NotGit);
        std::fs::remove_file(root.join(".git")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        let first = commit(&root, "first");
        commit(&root, "second");
        let now = view(root.to_str(), &first, true);
        assert_eq!((now.state, now.error, now.newer), (Stand::Local, None, Some(1)));
        // A plan of another project, or something that isn't a commit.
        for plan in ["abcdef123", "--all", "", "HEAD~1"] {
            assert_eq!(view(root.to_str(), plan, false).newer, None, "{plan}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_the_name_is_taken_from_an_address() {
        for url in ["https://github.com/o/r.git", "https://github.com/o/r", "https://me:secret@github.com/o/r.git", "git@github.com:o/r.git", "ssh://git@github.com/o/r.git/"] {
            assert_eq!(on_github(url).as_deref(), Some("o/r"), "{url}");
        }
        for url in
            ["https://example.com/o/r.git", "/some/where", "https://github.com/o", "https://github.com/o/r/x", "https://github.com.example.com/o/r", "https://github.com/o/r\"><b>"]
        {
            assert_eq!(on_github(url), None, "{url}");
        }
        assert_eq!(without_password("fatal: unable to access 'https://me:se@cret@github.com/o/r/': no"), "fatal: unable to access 'https://github.com/o/r/': no");
        assert_eq!(without_password("fatal: no@where"), "fatal: no@where");
    }
}

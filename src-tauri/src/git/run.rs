//! Starting the git of this computer. Signing in is left to it, and it may not ask for anything.

use crate::process::{add_path, finish};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

type Res<T> = Result<T, String>;

pub(crate) struct Git {
    program: PathBuf,
    folder: PathBuf,
}

impl Git {
    /// None if this computer has no git.
    pub fn of(folder: &Path) -> Option<Self> {
        Some(Self { program: program()?, folder: folder.into() })
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        // The names of files are taken as they are, and a question that nobody can answer is a failure.
        command.env("LC_ALL", "C").env("GIT_LITERAL_PATHSPECS", "1");
        command.env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "").env("SSH_ASKPASS", "").env("GCM_INTERACTIVE", "never");
        add_path(&mut command, None);
        command
    }

    /// For looking. Nothing that the repository would have git start on the way is started.
    pub fn run(&self, args: &[&str], limit: u64) -> Res<String> {
        let mut command = self.command();
        command.args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-C"]).arg(&self.folder).args(args).env("GIT_OPTIONAL_LOCKS", "0");
        let out = finish(command, Duration::from_secs(limit))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let line = said.lines().find(|l| l.starts_with("fatal:") || l.starts_with("error:")).or_else(|| said.lines().next()).unwrap_or("it failed");
        Err(format!("Git says: {}", without_password(line)))
    }

    /// For what the user asked for, with their own settings and hooks. If it fails, all that git said is the reason.
    pub fn act(&self, args: &[&str], limit: u64) -> Res<()> {
        let mut command = self.command();
        command.arg("-C").arg(&self.folder).args(args);
        let out = finish(command, Duration::from_secs(limit))?;
        if out.status.success() {
            return Ok(());
        }
        let said = [out.stderr, out.stdout].map(|t| String::from_utf8_lossy(&t).trim().to_string());
        let lines: Vec<_> = said.iter().flat_map(|t| t.lines()).filter(|l| !l.trim().is_empty()).take(15).collect();
        Err(format!("Git says: {}", if lines.is_empty() { "it failed".into() } else { without_password(&lines.join("\n")) }))
    }

    pub fn ask(&self, args: &[&str]) -> Option<String> {
        self.run(args, 10).ok().filter(|t| !t.is_empty())
    }
}

/// `https://name:password@host` as `https://host`.
pub(crate) fn without_password(text: &str) -> String {
    let mut parts = text.split("://");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |all, part| {
        let host = part.find(['/', ' ', '\'', '\n']).unwrap_or(part.len());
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
pub(crate) mod tests {
    use super::*;

    /// The user's own settings, such as signing, stay out of it.
    pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
        let mut command = Command::new(program().unwrap());
        command.arg("-C").arg(dir).args(["-c", "user.name=Test", "-c", "user.email=test@example.com"]).args(args);
        let out = command.env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" }).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().into()
    }

    #[test]
    fn a_password_in_an_address_is_never_shown() {
        assert_eq!(without_password("fatal: unable to access 'https://me:se@cret@github.com/o/r/': no"), "fatal: unable to access 'https://github.com/o/r/': no");
        assert_eq!(without_password("fatal: no@where"), "fatal: no@where");
    }
}

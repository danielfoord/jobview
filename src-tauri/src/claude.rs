//! Adds JobView to Claude Code as an MCP server, and takes it out again.
//!
//! Claude Code's own command does it: its settings are only read here, never written. They are for the whole user,
//! so the server is there in every project.

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

const NAME: &str = "jobview";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stand {
    /// Claude Code isn't on this computer, or can't be found.
    Missing,
    /// This JobView is where it won't stay, such as in a disk image.
    Unsettled,
    Off,
    On,
    /// Claude Code has a `jobview` that starts something else, such as a copy that was moved.
    Other,
}

#[derive(Debug, Serialize)]
pub struct View {
    state: Stand,
    /// What Claude Code starts now.
    command: Option<String>,
    /// To do the same in a terminal.
    by_hand: String,
}

pub struct Claude {
    program: Option<PathBuf>,
    settings: PathBuf,
    /// This JobView.
    own: PathBuf,
}

impl Claude {
    pub fn find() -> Res<Self> {
        let home = dirs::home_dir().ok_or("There is no home folder.")?;
        let settings = std::env::var_os("CLAUDE_CONFIG_DIR").map_or(home.clone(), PathBuf::from).join(".claude.json");
        // An AppImage runs from a folder that is gone afterwards.
        let own = std::env::var_os("APPIMAGE").map(PathBuf::from).map_or_else(std::env::current_exe, Ok).map_err(|e| e.to_string())?;
        Ok(Self { program: program(&home), settings, own })
    }

    /// Claude Code's entry for JobView.
    fn entry(&self) -> Res<Option<Value>> {
        let text = match std::fs::read(&self.settings) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Can't read {}: {e}", self.settings.display())),
        };
        let all: Value = serde_json::from_slice(&text).map_err(|e| format!("Can't read {}: {e}", self.settings.display()))?;
        Ok(all["mcpServers"].get(NAME).cloned())
    }

    fn is_own(&self, entry: &Value) -> bool {
        entry["command"].as_str().is_some_and(|c| Path::new(c) == self.own) && entry["args"] == serde_json::json!(["mcp"])
    }

    pub fn view(&self) -> Res<View> {
        let entry = self.entry()?;
        let own = self.own.to_string_lossy();
        let state = match &entry {
            _ if self.program.is_none() => Stand::Missing,
            Some(e) if self.is_own(e) => Stand::On,
            // macOS runs a download from a random place until it is moved.
            _ if own.contains("/AppTranslocation/") || own.starts_with("/Volumes/JobView") => Stand::Unsettled,
            Some(_) => Stand::Other,
            None => Stand::Off,
        };
        let command = entry.map(|e| e["command"].as_str().or(e["url"].as_str()).unwrap_or("something unknown").to_string());
        Ok(View { state, command, by_hand: format!("claude mcp add --scope user {NAME} -- \"{own}\" mcp") })
    }

    pub fn set(&self, on: bool) -> Res<()> {
        if on && self.view()?.state == Stand::Unsettled {
            return Err("Move JobView to Applications first, and start it from there.".into());
        }
        let before = self.entry()?;
        if before.is_some() {
            self.run(&["mcp", "remove", "--scope", "user", NAME])?;
        }
        if on {
            let own = self.own.to_str().ok_or("JobView is in a folder whose name Claude Code can't take.")?;
            if let Err(e) = self.run(&["mcp", "add", "--scope", "user", NAME, "--", own, "mcp"]) {
                if let Some(before) = before {
                    self.run(&["mcp", "add-json", "--scope", "user", NAME, &before.to_string()])?;
                }
                return Err(e);
            }
        }
        // Whatever the command says, this is what counts.
        let done = match self.entry()? {
            Some(e) => on && self.is_own(&e),
            None => !on,
        };
        if done { Ok(()) } else { Err(format!("Claude Code didn't change its settings in {}.", self.settings.display())) }
    }

    fn run(&self, args: &[&str]) -> Res<()> {
        let program = self.program.as_ref().ok_or("Can't find Claude Code.")?;
        let mut command = Command::new(program);
        command.args(args);
        // A `claude` from npm needs `node`, which is mostly next to it.
        let near = program.parent().map(Path::to_path_buf).into_iter().chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = std::env::join_paths(near.chain(std::env::split_paths(&path))) {
            command.env("PATH", path);
        }
        // Not in a project, which could have a `jobview` of its own.
        if let Some(home) = dirs::home_dir() {
            command.current_dir(home);
        }
        let out = finish(command, Duration::from_secs(30))?;
        if out.status.success() {
            return Ok(());
        }
        let said = [out.stderr, out.stdout].map(|t| String::from_utf8_lossy(&t).trim().to_string()).into_iter().find(|t| !t.is_empty());
        Err(format!("Claude Code says: {}", said.unwrap_or_else(|| out.status.to_string())))
    }
}

/// An app doesn't get the PATH of the terminal, so this looks where Claude Code is installed, then asks the shell.
fn program(home: &Path) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    folders.extend([".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin", ".volta/bin"].map(|f| home.join(f)));
    folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    folders.extend(std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("npm")));
    let found = folders.iter().filter(|f| f.is_absolute()).flat_map(|f| names.iter().map(|n| f.join(n))).find(|f| f.is_file());
    found.or_else(from_shell)
}

/// For Node version managers, which only the shell knows about.
fn from_shell() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let mut command = Command::new(std::env::var_os("SHELL")?);
    command.args(["-lic", "command -v claude"]);
    let out = finish(command, Duration::from_secs(5)).ok()?;
    // The user's own start-up files may print something too.
    String::from_utf8_lossy(&out.stdout).lines().rev().map(|l| PathBuf::from(l.trim())).find(|p| p.is_absolute() && p.is_file())
}

/// Runs it to the end, but not for longer than `limit`. For programs that say little.
fn finish(mut command: Command, limit: Duration) -> Res<Output> {
    let name = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let mut child = command.spawn().map_err(|e| format!("Can't start {name}: {e}"))?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name} didn't answer."));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Stands in for Claude Code: keeps its settings the same way, and what it was asked in `asked`.
    const FAKE: &str = r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
echo "$*" >> asked
case "$2" in
  remove) echo '{"other":1,"mcpServers":{}}' > settings ;;
  add) [ -e broken ] && { echo "not allowed here" >&2; exit 1; }
    echo "{\"mcpServers\":{\"jobview\":{\"type\":\"stdio\",\"command\":\"$7\",\"args\":[\"$8\"]}}}" > settings ;;
  add-json) echo "{\"mcpServers\":{\"jobview\":$6}}" > settings ;;
esac
"#;

    fn claude(name: &str, settings: Option<&str>) -> (Claude, PathBuf) {
        let dir = std::env::temp_dir().join(format!("jobview-claude-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("claude");
        std::fs::write(&program, FAKE).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        if let Some(settings) = settings {
            std::fs::write(dir.join("settings"), settings).unwrap();
        }
        (Claude { program: Some(program), settings: dir.join("settings"), own: "/Applications/Job View.app/jobview".into() }, dir)
    }

    fn state(claude: &Claude) -> Stand {
        claude.view().unwrap().state
    }

    const OLD: &str = r#"{"mcpServers":{"jobview":{"command":"/old/jobview","args":["mcp"],"env":{"A":"b"}}}}"#;

    #[test]
    fn it_is_added_and_removed() {
        let (claude, dir) = claude("add", None);
        assert_eq!(state(&claude), Stand::Off);
        claude.set(true).unwrap();
        assert_eq!(state(&claude), Stand::On);
        claude.set(false).unwrap();
        assert_eq!(state(&claude), Stand::Off);
        let asked = std::fs::read_to_string(dir.join("asked")).unwrap();
        assert_eq!(asked, "mcp add --scope user jobview -- /Applications/Job View.app/jobview mcp\nmcp remove --scope user jobview\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_copy_is_replaced() {
        let (claude, dir) = claude("other", Some(OLD));
        let view = claude.view().unwrap();
        assert_eq!((view.state, view.command.as_deref()), (Stand::Other, Some("/old/jobview")));
        claude.set(true).unwrap();
        assert_eq!(state(&claude), Stand::On);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_there_comes_back_if_it_cant_be_added() {
        let (claude, dir) = claude("broken", Some(OLD));
        std::fs::write(dir.join("broken"), "").unwrap();
        assert_eq!(claude.set(true).unwrap_err(), "Claude Code says: not allowed here");
        let entry = claude.entry().unwrap().unwrap();
        assert_eq!((entry["command"].as_str(), entry["env"]["A"].as_str()), (Some("/old/jobview"), Some("b")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_copy_that_wont_stay_isnt_added() {
        let (mut claude, dir) = claude("moved", None);
        claude.own = "/Volumes/JobView/JobView.app/Contents/MacOS/jobview".into();
        assert_eq!(state(&claude), Stand::Unsettled);
        assert!(claude.set(true).is_err());
        assert!(!dir.join("asked").exists());
        claude.program = None;
        assert_eq!(state(&claude), Stand::Missing);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn settings_that_cant_be_read_are_left_alone() {
        let (claude, dir) = claude("damaged", Some("{ not json"));
        assert!(claude.view().is_err() && claude.set(true).is_err() && claude.set(false).is_err());
        assert!(!dir.join("asked").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

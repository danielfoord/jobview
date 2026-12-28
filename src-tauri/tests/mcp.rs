//! `jobview mcp` as Claude Code starts it: a program in some folder, asked over its standard input.

use jobview_lib::settings::Settings;
use jobview_lib::store::Store;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Server(Child, ChildStdin, BufReader<ChildStdout>);

impl Server {
    fn start(folder: &Path, data: &Path, project: Option<&Path>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_jobview"));
        command.arg("mcp").current_dir(folder).env("JOBVIEW_DATA", data).env_remove("JOBVIEW_PROJECT").stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(project) = project {
            command.env("JOBVIEW_PROJECT", project);
        }
        let mut child = command.spawn().unwrap();
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        Self(child, to, BufReader::new(from))
    }

    /// The answer and what is said beside it, or why it is refused.
    fn try_to(&mut self, tool: &str, arguments: Value) -> Result<(Value, String), String> {
        writeln!(self.1, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
        let mut line = String::new();
        self.2.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        let said = |n: usize| answer["result"]["content"][n]["text"].as_str().unwrap_or_default().to_string();
        if answer["result"]["isError"] == true { Err(said(0)) } else { Ok((serde_json::from_str(&said(0)).unwrap(), said(1))) }
    }

    fn ask(&mut self, tool: &str, arguments: Value) -> (Value, String) {
        self.try_to(tool, arguments).unwrap()
    }

    fn project(&mut self) -> (String, String) {
        let (overview, said) = self.ask("overview", json!({}));
        (overview["project"].as_str().unwrap().into(), said)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn make(folder: &Path, data: &Path, name: &str) -> PathBuf {
    let store = Store::start(folder, data, name, &["Build".into()]).unwrap();
    Settings::change(data, |s| s.open(store.path().into(), name.into())).unwrap();
    folder.into()
}

/// Parts for a new project once went into the list of the one that was open last.
#[test]
fn a_project_made_while_the_server_runs_gets_the_calls() {
    let dir = std::env::temp_dir().join(format!("jobview-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (data, shed) = (dir.join("data"), dir.join("shed"));
    std::fs::create_dir_all(&shed).unwrap();
    let desk = make(&dir.join("desk"), &data, "Desk");
    let mut server = Server::start(&shed, &data, None);
    let (project, said) = server.project();
    assert!(project == "Desk" && said.contains("JobView opened it last"), "{project}: {said}");

    let add = |name: &str| json!({ "changes": [{ "do": "add_part", "name": name, "category": "Wood" }], "preview": false });
    assert!(server.try_to("change_list", add("Shingle")).unwrap_err().contains("which project"));

    make(&shed, &data, "Shed");
    let (_, said) = server.ask("change_list", add("Shingle"));
    assert!(said.contains("which is now there"), "{said}");
    assert_eq!(server.project(), ("Shed".into(), String::new()));
    let mut other = add("Drawer");
    other["project"] = json!("desk");
    server.ask("change_list", other);

    let has = |folder: &Path, name: &str| Store::open(folder, &data).unwrap().state().unwrap().parts.iter().any(|p| p.part.name == name);
    assert!(has(&shed, "Shingle") && !has(&desk, "Shingle"));
    assert!(has(&desk, "Drawer") && !has(&shed, "Drawer"));

    // Whoever sets JOBVIEW_PROJECT has chosen, wherever that is.
    assert_eq!(Server::start(&shed, &data, Some(&desk)).project(), ("Desk".into(), String::new()));
    // Windows keeps the folder that a program runs in.
    drop(server);
    std::fs::remove_dir_all(&dir).unwrap();
}

//! The back end over HTTP, for working on the pages in a browser with `npm run dev`.
//! Listens on this machine only. Uses JOBVIEW_DB, or a database that is gone when it stops.
//! JOBVIEW_PLAN: another snapshot.json in place of the built-in plan, to try what a newer one does.

use jobview_lib::backup::Backup;
use jobview_lib::claude::Claude;
use jobview_lib::log::Log;
use jobview_lib::plan::Snapshot;
use jobview_lib::stepview;
use jobview_lib::store::{Store, export};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

fn plan() -> Result<Snapshot, String> {
    let Some(file) = std::env::var_os("JOBVIEW_PLAN") else { return jobview_lib::project() };
    let text = std::fs::read_to_string(file).map_err(|e| format!("JOBVIEW_PLAN: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("JOBVIEW_PLAN: {e}"))
}

fn main() -> Result<(), String> {
    let mut store = match std::env::var_os("JOBVIEW_DB") {
        Some(file) => Store::open(file.as_ref())?,
        None => Store::in_memory()?,
    };
    store.load(&plan()?)?;
    // JOBVIEW_BACKUP: a folder for backups. Without it there are none.
    let backup = std::env::var_os("JOBVIEW_DB").map(|db| Backup::new(db.into(), std::env::var_os("JOBVIEW_BACKUP").map(Into::into), None));
    let port: u16 = std::env::var("PORT").ok().map_or(Ok(1430), |p| p.parse()).map_err(|e| format!("PORT: {e}"))?;
    let page = format!("http://127.0.0.1:{port}");
    let listener = TcpListener::bind(("127.0.0.1", port + 1)).map_err(|e| e.to_string())?;
    println!("Serving {page}, which needs `npm run dev`");
    let store = Mutex::new(store);
    std::thread::scope(|threads| {
        if let Some(backup) = &backup {
            threads.spawn(|| backup.watch(|| ()));
        }
        for stream in listener.incoming().flatten() {
            threads.spawn(|| answer(stream, &store, backup.as_ref(), &page).unwrap_or_else(|e| eprintln!("{e}")));
        }
    });
    Ok(())
}

fn answer(mut stream: TcpStream, store: &Mutex<Store>, backup: Option<&Backup>, page: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let (mut length, mut origin) = (0, String::new());
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        if let Some((name, value)) = line.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "origin" => origin = value.trim().into(),
                _ => {}
            }
        }
        line.clear();
    }
    let mut body = vec![0; length.min(1 << 20)];
    reader.read_exact(&mut body)?;
    // Other pages open in the browser mustn't reach it.
    let result = if origin == page { call(&body, store, backup) } else { Err("Not from here.".into()) };
    let (code, text) = match result {
        Ok(bytes) => ("200 OK", bytes),
        Err(text) => ("400 Bad Request", text.into_bytes()),
    };
    write!(stream, "HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len())?;
    stream.write_all(&text)
}

fn call(body: &[u8], store: &Mutex<Store>, backup: Option<&Backup>) -> Result<Vec<u8>, String> {
    let mut args: serde_json::Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let text = |v: serde_json::Value| Ok(v.to_string().into_bytes());
    match (args["command"].as_str(), backup) {
        (Some("backup_state"), Some(b)) => return text(serde_json::json!(b.last())),
        (Some("backup_state"), None) => return text(serde_json::json!(jobview_lib::backup::View { state: jobview_lib::backup::Stand::Off, ..Default::default() })),
        (Some("back_up"), Some(b)) => return text(b.act(serde_json::from_value(args["action"].take()).map_err(|e| e.to_string())?, store, &plan()?)?.into()),
        (Some("back_up"), None) => return Err("Set JOBVIEW_DB to try backups.".into()),
        (Some("claude_state"), _) => return text(serde_json::json!(Claude::find()?.view()?)),
        // Not in the real settings: this program is only for trying things out.
        (Some("set_claude"), _) if std::env::var_os("CLAUDE_CONFIG_DIR").is_none() => return Err("Set CLAUDE_CONFIG_DIR to another folder to try this.".into()),
        (Some("set_claude"), _) => return text(serde_json::json!(Claude::find()?.set(args["on"] == true)?)),
        (Some(command @ ("log_error" | "show_log")), _) => {
            let log = Log::new(std::env::var_os("JOBVIEW_DB").ok_or("Set JOBVIEW_DB to have a log.")?.as_ref());
            if command == "show_log" {
                log.show()?;
            } else {
                log.write(args["text"].as_str().unwrap_or_default());
            }
            return Ok(vec![]);
        }
        _ => {}
    }
    let mut store = store.lock().map_err(|e| e.to_string())?;
    let state = match args["command"].as_str() {
        Some("load") => store.state()?,
        Some("repo_state") => {
            let (folder, plan) = store.connection()?;
            drop(store); // asking the server can take seconds
            return text(serde_json::json!(jobview_lib::repo::view(folder.as_deref(), &plan, args["look"] == true)));
        }
        Some("history") => return text(serde_json::json!(store.history()?)),
        Some("change") => store.change(serde_json::from_value(args["change"].take()).map_err(|e| e.to_string())?)?,
        Some("preview") => {
            let done = store.make(serde_json::from_value(args["change"].take()).map_err(|e| e.to_string())?, true)?;
            return serde_json::to_vec(&done).map_err(|e| e.to_string());
        }
        Some("export") => return export(&store.state()?, args["what"].as_str().unwrap_or_default()).map(String::into_bytes),
        Some(what @ ("mesh" | "show")) => {
            let model = store.model(args["item"].as_str().unwrap_or_default(), args["n"].as_u64().unwrap_or_default() as usize)?;
            drop(store); // reading a file can take seconds
            return if what == "mesh" { stepview::mesh(&model) } else { stepview::show(&model).map(|()| vec![]) };
        }
        _ => return Err("No such command.".into()),
    };
    serde_json::to_vec(&state).map_err(|e| e.to_string())
}

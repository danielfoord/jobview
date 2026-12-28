//! The back end over HTTP, for working on the pages in a browser with `npm run dev`.
//! Listens on this machine only. JOBVIEW_DATA: the folder for the app's data, instead of one that is gone when it
//! stops. JOBVIEW_PROJECT: the project to begin with.

use jobview_lib::claude::Claude;
use jobview_lib::log::Log;
use jobview_lib::settings::Settings;
use jobview_lib::spreadsheets::export;
use jobview_lib::store::Store;
use jobview_lib::{bambustudio, began, boardview, git, import, link, open, stepview};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;

struct Served {
    store: Mutex<Option<Store>>,
    data: PathBuf,
}

fn main() -> Result<(), String> {
    let data = std::env::var_os("JOBVIEW_DATA").map_or_else(|| std::env::temp_dir().join(format!("jobview-serve-{}", std::process::id())), PathBuf::from);
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let store = std::env::var_os("JOBVIEW_PROJECT").map(|p| open(p.as_ref(), &data)).transpose()?;
    let port: u16 = std::env::var("PORT").ok().map_or(Ok(1430), |p| p.parse()).map_err(|e| format!("PORT: {e}"))?;
    let page = format!("http://127.0.0.1:{port}");
    let listener = TcpListener::bind(("127.0.0.1", port + 1)).map_err(|e| e.to_string())?;
    println!("Serving {page}, which needs `npm run dev`");
    let served = Served { store: Mutex::new(store), data };
    std::thread::scope(|threads| {
        for stream in listener.incoming().flatten() {
            threads.spawn(|| answer(stream, &served, &page).unwrap_or_else(|e| eprintln!("{e}")));
        }
    });
    Ok(())
}

fn answer(mut stream: TcpStream, served: &Served, page: &str) -> std::io::Result<()> {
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
    let result = if origin == page { call(&body, served) } else { Err("Not from here.".into()) };
    let (code, text) = match result {
        Ok(bytes) => ("200 OK", bytes),
        Err(text) => ("400 Bad Request", text.into_bytes()),
    };
    write!(stream, "HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len())?;
    stream.write_all(&text)
}

fn call(body: &[u8], served: &Served) -> Result<Vec<u8>, String> {
    let args: Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let given = |name: &str| args[name].as_str().unwrap_or_default().to_string();
    let text = |v: Value| Ok(v.to_string().into_bytes());
    let mut store = served.store.lock().map_err(|e| e.to_string())?;
    let command = given("command");
    let folder = PathBuf::from(given("folder"));
    match command.as_str() {
        "start" => return text(json!(began(store.as_ref(), &served.data))),
        "forget_projects" => return Settings::change(&served.data, Settings::forget).map(|()| vec![]),
        "open_project" => *store = Some(open(&folder, &served.data)?),
        "new_project" => {
            let stages: Vec<String> = serde_json::from_value(args["stages"].clone()).map_err(|e| e.to_string())?;
            *store = Some(Store::start(&folder, &served.data, args["name"].as_str().unwrap_or_default(), &stages)?);
        }
        "move_data" => {
            let (new, report) = import::import(&import::database(&served.data).ok_or("There is no database of an older JobView.")?, &folder, &served.data)?;
            *store = Some(new);
            return text(json!(report));
        }
        // In a browser the page has it in its address.
        "asked" => {
            let url = given("url").parse().map_err(|_| "That isn't a link.")?;
            return text(json!(link::read(&url, store.as_ref().map(Store::path))?));
        }
        "claude_state" => return text(json!(Claude::find()?.view()?)),
        // Not in the real settings: this program is only for trying things out.
        "set_claude" if std::env::var_os("CLAUDE_CONFIG_DIR").is_none() => return Err("Set CLAUDE_CONFIG_DIR to another folder to try this.".into()),
        "set_claude" => return text(json!(Claude::find()?.set(args["on"] == true)?)),
        "show_log" => return Log::new(&served.data).show().map(|()| vec![]),
        "log_error" => {
            Log::new(&served.data).write(&given("text"));
            return Ok(vec![]);
        }
        _ => {}
    }
    let s = store.as_mut().ok_or("No project is open.")?;
    let project = s.path().to_path_buf();
    match command.as_str() {
        "load" => text(json!(s.state()?)),
        "change" => text(json!(s.change(serde_json::from_value(args["change"].clone()).map_err(|e| e.to_string())?)?)),
        "preview" => text(json!(s.make(serde_json::from_value(args["change"].clone()).map_err(|e| e.to_string())?, true)?)),
        "export" => export(&s.state()?, &given("what")).map(String::into_bytes),
        "open_project" | "new_project" => {
            let name = s.state()?.name;
            Settings::change(&served.data, |x| x.open(project, name)).map(|()| vec![])
        }
        // The rest can take seconds.
        "git_state" => {
            drop(store);
            text(json!(git::view(&project)))
        }
        "git_log" => {
            drop(store);
            text(json!(git::log(&project)?))
        }
        "git_do" => {
            drop(store);
            jobview_lib::git_act(&project, &given("what"), &given("text")).map(|()| vec![])
        }
        "mesh" | "show" => {
            let model = s.model(&serde_json::from_value(args["of"].clone()).map_err(|e| e.to_string())?)?;
            drop(store);
            if command == "mesh" { stepview::mesh(&model) } else { stepview::show(&model).map(|()| vec![]) }
        }
        "show_board" => {
            let board = s.board(&serde_json::from_value(args["of"].clone()).map_err(|e| e.to_string())?)?;
            drop(store);
            boardview::show(&board).map(|()| vec![])
        }
        "show_print" => {
            let file = s.print(&serde_json::from_value(args["of"].clone()).map_err(|e| e.to_string())?)?;
            drop(store);
            bambustudio::show(&file).map(|()| vec![])
        }
        _ => Err("No such command.".into()),
    }
}

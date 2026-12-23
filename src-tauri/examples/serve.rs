//! The back end over HTTP, for working on the pages in a browser with `npm run dev`.
//! Listens on this machine only. Uses JOBCARD_DB, or a database that is gone when it stops.

use jobcard_lib::store::{Store, export};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

fn main() -> Result<(), String> {
    let mut store = match std::env::var_os("JOBCARD_DB") {
        Some(file) => Store::open(file.as_ref())?,
        None => Store::in_memory()?,
    };
    store.load(&jobcard_lib::project()?)?;
    let listener = TcpListener::bind("127.0.0.1:1431").map_err(|e| e.to_string())?;
    println!("Serving on http://127.0.0.1:1431, behind `npm run dev`");
    for stream in listener.incoming().flatten() {
        if let Err(e) = answer(stream, &mut store) {
            eprintln!("{e}");
        }
    }
    Ok(())
}

fn answer(mut stream: TcpStream, store: &mut Store) -> std::io::Result<()> {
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
    let result = if origin == "http://127.0.0.1:1430" { call(&body, store) } else { Err("Not from here.".into()) };
    let (code, text) = match result {
        Ok(text) => ("200 OK", text),
        Err(text) => ("400 Bad Request", text),
    };
    write!(stream, "HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())
}

fn call(body: &[u8], store: &mut Store) -> Result<String, String> {
    let mut args: serde_json::Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    let state = match args["command"].as_str() {
        Some("load") => store.state()?,
        Some("change") => store.change(serde_json::from_value(args["change"].take()).map_err(|e| e.to_string())?)?,
        Some("export") => return export(&store.state()?, args["what"].as_str().unwrap_or_default()),
        _ => return Err("No such command.".into()),
    };
    serde_json::to_string(&state).map_err(|e| e.to_string())
}

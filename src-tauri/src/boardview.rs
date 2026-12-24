//! Opening a circuit board in BoardView, another app: <https://github.com/danielfoord/boardview>.

/// `boardview://open?file=…`
#[cfg(any(test, target_os = "macos"))]
fn link(board: &str) -> String {
    let mut url = tauri::Url::parse("boardview://open").expect("a fixed link");
    url.query_pairs_mut().append_pair("file", board);
    // A space is written as "+", which not everything reads as one. A plus itself is "%2B".
    url.as_str().replace('+', "%20")
}

#[cfg(target_os = "macos")]
fn opened(board: &str) -> bool {
    std::process::Command::new("open").arg(link(board)).output().is_ok_and(|o| o.status.success())
}

/// Apps get links only on macOS. Elsewhere the board opens in the app that the system has for it.
#[cfg(not(target_os = "macos"))]
fn opened(board: &str) -> bool {
    tauri_plugin_opener::open_path(board, None::<&str>).is_ok()
}

pub fn show(board: &str) -> Result<(), String> {
    if opened(board) { Ok(()) } else { Err("Can't open BoardView. Is it installed? It is at github.com/danielfoord/boardview.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_the_board() {
        let file = "/a b/R&D #1/Gerät+.kicad_pcb";
        let link = link(file);
        assert_eq!(link, "boardview://open?file=%2Fa%20b%2FR%26D%20%231%2FGer%C3%A4t%2B.kicad_pcb");
        let read: Vec<_> = tauri::Url::parse(&link).unwrap().query_pairs().into_owned().collect();
        assert_eq!(read, [("file".to_string(), file.to_string())]);
    }
}

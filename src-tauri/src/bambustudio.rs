//! Opening a print file in Bambu Studio, the slicer for Bambu Lab's printers.

/// As the app itself is called, wherever it is installed.
#[cfg(target_os = "macos")]
fn opened(file: &str) -> bool {
    std::process::Command::new("open").args(["-b", "com.bambulab.bambu-studio", file]).output().is_ok_and(|o| o.status.success())
}

/// Elsewhere the file opens in the app that the system has for it.
#[cfg(not(target_os = "macos"))]
fn opened(file: &str) -> bool {
    tauri_plugin_opener::open_path(file, None::<&str>).is_ok()
}

pub fn show(file: &str) -> Result<(), String> {
    if opened(file) { Ok(()) } else { Err("Can't open Bambu Studio. Is it installed?".into()) }
}

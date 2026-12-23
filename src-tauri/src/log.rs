//! What went wrong, in `jobview.log` next to the database. The app can open it: Help ▸ Open Error Log.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Then it starts anew, and the old one stays as `jobview.old.log`.
const FULL: u64 = 1 << 20;

pub struct Log(PathBuf);

impl Log {
    pub fn new(db: &Path) -> Self {
        Self(db.with_extension("log"))
    }

    /// Never fails: there is nowhere left to say so.
    pub fn write(&self, text: &str) {
        eprintln!("[jobview] {text}");
        let now = rusqlite::Connection::open_in_memory().and_then(|db| db.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get::<_, String>(0)));
        if std::fs::metadata(&self.0).is_ok_and(|m| m.len() > FULL) {
            let _ = std::fs::rename(&self.0, self.0.with_extension("old.log"));
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&self.0);
        let _ = file.and_then(|mut f| writeln!(f, "{} JobView {}: {text}", now.unwrap_or_default(), env!("CARGO_PKG_VERSION")));
    }

    /// Opens it in the system's own app for that.
    pub fn show(&self) -> Result<(), String> {
        if !self.0.exists() {
            return Err("No errors so far, so there is no log yet.".into());
        }
        tauri_plugin_opener::open_path(&self.0, None::<&str>).map_err(|e| format!("Can't open {}: {e}", self.0.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_adds_to_the_log_and_starts_anew_when_it_is_full() {
        let dir = std::env::temp_dir().join(format!("jobview-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = Log::new(&dir.join("jobview.db"));
        assert!(log.show().is_err());
        log.write("The first");
        log.write("The second");
        let text = std::fs::read_to_string(dir.join("jobview.log")).unwrap();
        assert!(text.lines().count() == 2 && text.contains("The first") && text.starts_with("20"), "{text}");
        log.write(&"x".repeat(FULL as usize));
        log.write("The next");
        assert_eq!(std::fs::read_to_string(dir.join("jobview.log")).unwrap().lines().count(), 1);
        assert!(std::fs::read_to_string(dir.join("jobview.old.log")).unwrap().contains("The first"));
        let _ = std::fs::remove_dir_all(dir);
    }
}

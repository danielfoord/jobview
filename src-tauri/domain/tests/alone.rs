//! The domain knows nothing of files, their format, or the app.

use std::path::Path;

#[test]
fn the_domain_stands_alone() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut folders = vec![here.join("src")];
    let mut looked = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if entry.is_dir() {
                folders.push(entry);
                continue;
            }
            looked += 1;
            for line in std::fs::read_to_string(&entry).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")) {
                // What asks a path about the disk or a clock for the time, as well as what reads and writes.
                for not in [
                    "std::fs",
                    "std::io",
                    "std::env",
                    "std::process",
                    "canonicalize",
                    ".exists()",
                    ".is_file()",
                    ".is_dir()",
                    ".metadata()",
                    "toml::",
                    "tauri",
                    "Local::now",
                    "Utc::now",
                    "SystemTime",
                ] {
                    assert!(!line.contains(not), "{} has {not}: {line}", entry.display());
                }
            }
        }
    }
    assert!(looked > 10, "it looked at the wrong folder");
    let needs = std::fs::read_to_string(here.join("Cargo.toml")).unwrap();
    let needs = needs.split("[dependencies]").nth(1).unwrap().split("\n[").next().unwrap();
    let names: Vec<_> = needs.lines().filter_map(|l| l.split_once(" = ")).map(|(name, _)| name).collect();
    assert_eq!(names, ["serde", "serde_json", "indexmap", "chrono"], "is another one really a matter of the domain?");
}

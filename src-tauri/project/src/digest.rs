//! Whether a file of the design is as it was in a revision.

use crate::is_step;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// SHA-256 of what a file says. None if it can't be read. `version` changes with the file, which can be large: it is
/// read again only then.
pub fn digest_of(file: &Path, version: &str) -> Option<String> {
    static KNOWN: LazyLock<Mutex<HashMap<PathBuf, (String, String)>>> = LazyLock::new(Mutex::default);
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, digest)) = known().get(file).filter(|(v, _)| v == version) {
        return Some(digest.clone());
    }
    let digest = of(&std::fs::read(file).ok()?, is_step(file));
    known().insert(file.into(), (version.into(), digest.clone()));
    Some(digest)
}

/// Git may end the lines of a text differently on Windows, and each export of a STEP file has the time in its header.
/// Neither is a change of the design.
fn of(bytes: &[u8], step: bool) -> String {
    let mut all = Sha256::new();
    let time = if step { file_name(bytes) } else { 0..0 };
    let (before, after) = (&bytes[..time.start], &bytes[time.end..]);
    // As git tells them apart.
    if bytes.iter().take(8000).any(|b| *b == 0) {
        all.update(before);
        all.update(after);
    } else {
        for part in [before, after] {
            let mut from = 0;
            for at in part.windows(2).enumerate().filter(|(_, w)| w == b"\r\n").map(|(at, _)| at) {
                all.update(&part[from..at]);
                from = at + 1;
            }
            all.update(&part[from..]);
        }
    }
    all.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// `FILE_NAME('lid.step','2026-12-25T10:00:00',…);` in the header, or nothing.
fn file_name(bytes: &[u8]) -> std::ops::Range<usize> {
    let find = |what: &[u8], from: usize| bytes.get(from..)?.windows(what.len()).position(|w| w == what).map(|at| from + at);
    let data = find(b"DATA;", 0).unwrap_or(0);
    let Some(start) = find(b"FILE_NAME", 0).filter(|at| *at < data) else { return 0..0 };
    find(b";", start).filter(|end| *end < data).map_or(0..0, |end| start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_of_the_design_counts() {
        let step = |time: &str, size: &str, end: &str| {
            format!("ISO-10303-21;\nHEADER;\nFILE_NAME('a','{time}',('x'));\nENDSEC;\nDATA;\n#1=X({size},'FILE_NAME(2);');\nENDSEC;\n").replace('\n', end).into_bytes()
        };
        let is = of(&step("10:00", "1.", "\n"), true);
        assert_eq!(is.len(), 64);
        assert_eq!(is, of(&step("11:30", "1.", "\n"), true), "exported again");
        assert_eq!(is, of(&step("10:00", "1.", "\r\n"), true), "checked out on Windows");
        assert_ne!(is, of(&step("10:00", "2.", "\n"), true));
        assert_ne!(of(&step("10:00", "1.", "\n"), false), of(&step("11:30", "1.", "\n"), false), "in other files it is what they say");
        assert_ne!(of(b"\0a\r\nb", false), of(b"\0a\nb", false), "not in a file that is no text");
        assert_ne!(of(b"a\rb", false), of(b"ab", false));
        assert_eq!(of(b"", true), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }
}

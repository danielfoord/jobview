//! The names in a STEP file, without its shapes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

pub fn is_step(file: &Path) -> bool {
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
}

type Names = Arc<Vec<String>>;

/// What the products in a file are called. None if it isn't a STEP file or can't be read. `version` changes with the
/// file, which can be large: it is read again only then.
pub fn names(file: &Path, version: &str) -> Option<Names> {
    static KNOWN: LazyLock<Mutex<HashMap<PathBuf, (String, Names)>>> = LazyLock::new(Mutex::default);
    if !is_step(file) {
        return None;
    }
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, names)) = known().get(file).filter(|(v, _)| v == version) {
        return Some(names.clone());
    }
    let names = Arc::new(products(&std::fs::read(file).ok()?));
    known().insert(file.into(), (version.into(), names.clone()));
    Some(names)
}

/// The name is the second field of `PRODUCT('id','name',…)`. If that is empty, viewers show the first.
fn products(file: &[u8]) -> Vec<String> {
    let mut all = Vec::new();
    // Every entity is `#12=NAME(…)`.
    for at in file.iter().enumerate().filter(|(_, b)| **b == b'=').map(|(n, _)| n + 1) {
        let Some(rest) = file[at..].trim_ascii_start().strip_prefix(b"PRODUCT") else { continue };
        let Some(rest) = rest.trim_ascii_start().strip_prefix(b"(") else { continue };
        let Some((id, rest)) = text(rest) else { continue };
        let name = rest.trim_ascii_start().strip_prefix(b",").and_then(text).map(|(name, _)| name).filter(|n| !n.is_empty());
        all.push(name.unwrap_or(id));
    }
    all
}

/// A text in quotes at the start, in which a quote is doubled, and what follows it.
fn text(from: &[u8]) -> Option<(String, &[u8])> {
    let from = from.trim_ascii_start().strip_prefix(b"'")?;
    let mut raw = Vec::new();
    let mut at = 0;
    loop {
        match from.get(at)? {
            b'\'' if from.get(at + 1) == Some(&b'\'') => at += 1,
            b'\'' => return Some((decoded(&String::from_utf8_lossy(&raw)).trim().into(), &from[at + 1..])),
            _ => (),
        }
        if !matches!(from[at], b'\n' | b'\r') {
            raw.push(from[at]);
        }
        at += 1;
    }
}

/// Without the escapes of STEP: `\X2\00E9\X0\`, `\X4\…\X0\`, `\X\E9`, `\S\i` and `\\`.
fn decoded(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        out += &rest[..at];
        rest = &rest[at..];
        let wide = rest.strip_prefix("\\X2\\").or_else(|| rest.strip_prefix("\\X4\\")).and_then(|r| r.split_once("\\X0\\"));
        let byte = rest.strip_prefix("\\X\\").and_then(|r| Some((u8::from_str_radix(r.get(..2)?, 16).ok()?, &r[2..])));
        if let Some((hex, after)) = wide {
            let of = |n: usize| hex.as_bytes().chunks(n).filter_map(|c| u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Vec<_>>();
            if rest.starts_with("\\X2\\") {
                out += &String::from_utf16_lossy(&of(4).into_iter().map(|c| c as u16).collect::<Vec<_>>());
            } else {
                out.extend(of(8).into_iter().filter_map(char::from_u32));
            }
            rest = after;
        } else if let Some((b, after)) = byte {
            out.push(b as char);
            rest = after;
        } else if let Some(c) = rest.strip_prefix("\\S\\").and_then(|r| r.chars().next()) {
            out.push(char::from_u32(c as u32 + 128).unwrap_or(c));
            rest = &rest[3 + c.len_utf8()..];
        } else {
            out.push('\\');
            rest = rest.strip_prefix("\\\\").unwrap_or(&rest[1..]);
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_as_a_viewer_shows_them() {
        let file = b"#1=PRODUCT('Face','Face','',(#2));\n#3 = PRODUCT ( 'id' , 'Caf\\X2\\00E9\\X0\\ 5''\\X\\B0' ,'',());\n#4=PRODUCT('Knob','','',());\n#7=PRODUCT('','\\S\\i a\\\\b','',());\n#5=PRODUCT_DEFINITION('no','no',#1,#2);\n#6=X('a=PRODUCT');";
        assert_eq!(products(file), ["Face", "Café 5'°", "Knob", "é a\\b"]);
        assert!(products(b"#1=PRODUCT('cut off").is_empty());
    }
}

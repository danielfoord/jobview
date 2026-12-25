//! The components on a KiCad board, without its drawing.

use jobview_domain::Component;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

type Components = Arc<Vec<Component>>;

/// What is to be soldered to the board in this file. None if it isn't a board or can't be read, such as when it is only
/// half written. `version` changes with the file, which can be large: it is read again only then.
pub fn components(file: &Path, version: &str) -> Option<Components> {
    type Known = HashMap<PathBuf, (String, Option<Components>)>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("kicad_pcb")) {
        return None;
    }
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, all)) = known().get(file).filter(|(v, _)| v == version) {
        return all.clone();
    }
    let all = read(&std::fs::read(file).ok()?).map(Arc::new);
    known().insert(file.into(), (version.into(), all.clone()));
    all
}

fn read(file: &[u8]) -> Option<Vec<Component>> {
    let Some(Item::List(mut board)) = Items(file).next() else { return None };
    if board.word().as_deref() != Some("kicad_pcb") {
        return None;
    }
    let all = board.filter_map(|i| match i {
        Item::List(mut l) => l.word().is_some_and(|w| w == "footprint" || w == "module").then_some(l),
        Item::Word(_) => None,
    });
    Some(all.filter_map(component).collect())
}

/// None for what nobody solders there: a hole, a logo, or one that is left out on purpose.
fn component(mut footprint: Items) -> Option<Component> {
    let mut c = Component { footprint: footprint.word()?, ..Default::default() };
    for i in footprint {
        let Item::List(mut l) = i else { continue };
        let (Some(what), rest) = (l.word(), &mut l) else { continue };
        match what.as_str() {
            "attr" if rest.any(|i| matches!(i, Item::Word(w) if ["exclude_from_bom", "dnp", "board_only", "virtual"].contains(&w.as_str()))) => return None,
            // Up to KiCad 7 the first two are texts.
            "property" | "fp_text" => {
                let (Some(name), Some(text)) = (rest.word(), rest.word()) else { continue };
                match name.to_ascii_lowercase().as_str() {
                    "reference" => c.reference = text,
                    "value" => c.value = text,
                    "mpn" => c.mpn = text,
                    _ => (),
                }
            }
            _ => (),
        }
    }
    Some(c)
}

/// What is in a list, one after the other: `(a "b c" (d))`.
struct Items<'a>(&'a [u8]);

enum Item<'a> {
    Word(String),
    List(Items<'a>),
}

impl Items<'_> {
    /// The next one, if it is a word.
    fn word(&mut self) -> Option<String> {
        match self.next()? {
            Item::Word(w) => Some(w.trim().into()),
            Item::List(_) => None,
        }
    }
}

/// Where the text in quotes that starts here ends: the place of the last quote.
fn quoted(from: &[u8]) -> Option<usize> {
    let mut at = 1;
    loop {
        match from.get(at)? {
            b'"' => return Some(at),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

impl<'a> Iterator for Items<'a> {
    type Item = Item<'a>;

    /// It ends early where the file does.
    fn next(&mut self) -> Option<Item<'a>> {
        self.0 = self.0.trim_ascii_start();
        let (item, end) = match self.0.first()? {
            b'"' => {
                let end = quoted(self.0)?;
                let mut raw = Vec::new();
                let mut escaped = false;
                for &b in &self.0[1..end] {
                    escaped = b == b'\\' && !escaped;
                    if !escaped {
                        raw.push(b);
                    }
                }
                (Item::Word(String::from_utf8_lossy(&raw).into_owned()), end + 1)
            }
            b'(' => {
                let (mut at, mut depth) = (0, 0);
                loop {
                    match self.0.get(at)? {
                        b'"' => at += quoted(&self.0[at..])?,
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => (),
                    }
                    if depth == 0 {
                        break;
                    }
                    at += 1;
                }
                (Item::List(Items(&self.0[1..at])), at + 1)
            }
            _ => {
                let end = self.0.iter().position(|b| b.is_ascii_whitespace() || b"()\"".contains(b)).unwrap_or(self.0.len()).max(1);
                (Item::Word(String::from_utf8_lossy(&self.0[..end]).into_owned()), end)
            }
        };
        self.0 = &self.0[end..];
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = r#"(kicad_pcb (version 20260206) (general (thickness 1.6))
        (footprint "Resistor_SMD:R_0603" (layer "F.Cu") (property "Reference" "R1" (at 0 0)) (property "Value" "3.3k (1%) \"x\\") (attr smd)
            (pad "1" smd (property pad_prop_bga)) (model "a)b"))
        (footprint "lib:QFN" (property "Reference" "U1") (property "Value" "MCU") (property "MPN" " RP2040 "))
        (footprint "lib:Hole" (property "Reference" "H1") (attr exclude_from_pos_files exclude_from_bom))
        (footprint "lib:R" (property "Reference" "R9") (attr smd dnp))
        (gr_text "(footprint \"no\"" (at 1 1)))"#;

    #[test]
    fn components_are_read_and_what_isnt_soldered_left_out() {
        let of = |c: &Component| [&c.reference, &c.value, &c.footprint, &c.mpn].map(|s| s.clone());
        let all: Vec<_> = read(NEW.as_bytes()).unwrap().iter().map(of).collect();
        assert_eq!(all, [["R1", "3.3k (1%) \"x\\", "Resistor_SMD:R_0603", ""], ["U1", "MCU", "lib:QFN", "RP2040"]]);
        let old = r#"(kicad_pcb (version 20171130) (module lib:R_0603 (layer F.Cu) (fp_text reference R1 (at 0 0)) (fp_text value 10k (at 0 1)) (fp_text user %R (at 0 0))))"#;
        assert_eq!(read(old.as_bytes()).unwrap().iter().map(of).collect::<Vec<_>>(), [["R1", "10k", "lib:R_0603", ""]]);
    }

    #[test]
    fn half_a_file_or_another_is_no_board() {
        for n in 0..NEW.len() {
            assert!(read(&NEW.as_bytes()[..n]).is_none(), "{n}");
        }
        assert!(read(b"(kicad_sch (version 1))").is_none() && read(b"ISO-10303-21;").is_none() && read(b")").is_none());
        assert_eq!(read(b"(kicad_pcb)").unwrap(), []);
    }
}

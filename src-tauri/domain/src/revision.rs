//! A version of a part's design files, and what the user said of it.

use crate::check::Check;
use crate::design::{is_kicad, is_model, is_step};
use crate::order::Kind;
use crate::values::{checked, date, inside, some_date};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    /// From 1, without gaps.
    pub number: u32,
    #[serde(deserialize_with = "date")]
    pub made_on: String,
    /// What changed, and why.
    pub what: String,
    /// None while it waits for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    #[serde(default, deserialize_with = "some_date", skip_serializing_if = "Option::is_none")]
    pub reviewed_on: Option<String>,
    /// What the user said of it.
    #[serde(default)]
    pub comment: String,
    pub files: Vec<Kept>,
    /// How the tests went on these files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Check>,
    /// What came of the first one that was made. None until somebody says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial: Option<Trial>,
}

/// How the trial piece of a revision turned out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    pub outcome: Tried,
    #[serde(deserialize_with = "date")]
    pub on: String,
    /// What was measured and seen, or why none is needed.
    pub says: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tried {
    Passed,
    Failed,
    /// The user said that none is needed.
    Skipped,
}

impl Tried {
    /// The part can be made for good.
    pub(crate) fn releases(self) -> bool {
        self != Self::Failed
    }
}

impl Revision {
    pub(crate) fn has_step(&self) -> bool {
        self.files.iter().any(|f| is_step(Path::new(&f.file)))
    }
}

/// Only the user gives one, in JobView's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approved,
    SentBack,
}

/// A file as it was in a revision.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Its path in the design.
    #[serde(deserialize_with = "inside")]
    pub file: String,
    /// Another once its contents change.
    #[serde(deserialize_with = "sha256")]
    pub digest: String,
}

fn sha256<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    // It names a file where JobView keeps older ones, so it can't be anything else.
    let fits = |t: &String| t.len() == 64 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    checked(from, fits, "that isn't the digest of a file, which JobView writes itself")
}

/// What a file is, by the end of its name.
fn ends_in(file: &str, endings: &[&str]) -> bool {
    Path::new(file).extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What the others are made from: a script or a CAD file. There are many kinds of those, so it is told by what it isn't.
fn is_source(file: &str) -> bool {
    let made = ["gcode", "pdf", "png", "jpg", "jpeg", "svg", "csv", "txt", "md", "zip"];
    !is_model(Path::new(file)) && !is_kicad(Path::new(file)) && !for_the_maker(file) && !ends_in(file, &made)
}

/// Of a circuit board: Gerber and drill files, alone or packed together.
fn for_the_maker(file: &str) -> bool {
    ends_in(file, &["zip", "gbr", "gtl", "gbl", "gbrjob", "drl"])
}

/// What a revision still lacks for the kinds of the orders that make the part, in words: docs/domain-model.md.
pub(crate) fn lacking(kinds: &[Kind], files: &[&str]) -> Vec<&'static str> {
    let has = |fits: &dyn Fn(&str) -> bool| files.iter().any(|f| fits(f));
    let step = |f: &str| is_step(Path::new(f));
    let mut all: Vec<&str> = Vec::new();
    let mut needs = |there: bool, what| (!there && !all.contains(&what)).then(|| all.push(what));
    for kind in kinds {
        match kind {
            Kind::Print | Kind::Assemble => {
                needs(has(&is_source), "the source that it is drawn from, a script or a CAD file");
                needs(has(&step), "a STEP file");
                if *kind == Kind::Print {
                    needs(has(&|f| ends_in(f, &["3mf"])), "a 3MF print file");
                }
            }
            Kind::Solder => {
                needs(has(&|f| ends_in(f, &["kicad_pro"])), "a KiCad project");
                needs(has(&|f| ends_in(f, &["kicad_sch"])), "its schematic");
                needs(has(&|f| ends_in(f, &["kicad_pcb"])), "its board");
                needs(has(&for_the_maker), "the files for the board's maker");
            }
            Kind::Decide | Kind::Design | Kind::Check => {}
        }
    }
    // Nobody said yet how it is made. There has to be something to look at.
    needs(has(&|f| is_model(Path::new(f)) || is_kicad(Path::new(f))), "a STEP file");
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_needs_its_files() {
        let print = ["lid.py", "lid.step", "lid.3mf"];
        assert!(lacking(&[Kind::Print], &print).is_empty());
        for gone in 0..3 {
            let left: Vec<_> = print.iter().enumerate().filter(|(n, _)| *n != gone).map(|(_, f)| *f).collect();
            assert_eq!(lacking(&[Kind::Print], &left).len(), 1, "{left:?}");
        }
        assert!(lacking(&[Kind::Assemble], &["frame.FCStd", "frame.STEP"]).is_empty());
        let board = ["a.kicad_pro", "a.kicad_sch", "a.kicad_pcb", "gerbers.zip"];
        assert!(lacking(&[Kind::Solder], &board).is_empty());
        assert_eq!(lacking(&[Kind::Solder], &board[..3]), ["the files for the board's maker"]);
        assert_eq!(lacking(&[Kind::Print], &["lid.png", "lid.stl", "gerbers.zip"]).len(), 3, "none of them is what it is drawn from");
        assert_eq!(lacking(&[Kind::Print, Kind::Assemble], &[]).len(), 3, "each thing once");
        assert_eq!((lacking(&[], &["notes.md"]), lacking(&[], &["lid.stl"])), (vec!["a STEP file"], vec![]));
    }
}

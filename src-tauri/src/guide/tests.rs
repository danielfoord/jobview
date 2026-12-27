use super::*;
use crate::store::tests::{Kept, done, drawn};
use serde_json::json;

const PHASES: [Phase; 8] = [Phase::Requirements, Phase::Research, Phase::Decisions, Phase::Model, Phase::Checks, Phase::Review, Phase::Trial, Phase::Released];

fn said(s: &Kept) -> String {
    guide(&s.state().unwrap().designs[0], s.rules())
}

/// The guide for a part that is made in these ways.
fn made_by(kinds: &[Kind]) -> String {
    let mut d = drawn().state().unwrap().designs.remove(0);
    d.kinds = kinds.to_vec();
    guide(&d, Ok(None))
}

#[test]
fn each_phase_has_its_guide() {
    let mut d = drawn().state().unwrap().designs.remove(0);
    let mut seen = std::collections::HashSet::new();
    for phase in PHASES {
        d.phase = phase;
        let text = guide(&d, Ok(None));
        let name = text.lines().next().unwrap().trim_start_matches("# ").to_lowercase();
        assert_eq!(name, phase.to_string());
        assert!(seen.insert(name));
        assert_eq!(text.contains("# A printed part"), !matches!(phase, Phase::Review | Phase::Trial | Phase::Released), "{phase}: only while something is drawn");
    }
}

/// What a guide asks for is what a revision is refused without.
#[test]
fn a_guide_names_the_files_and_checks_of_the_domain() {
    for (kinds, title) in
        [(&[Kind::Print][..], "# A printed part"), (&[Kind::Solder], "# A circuit board"), (&[Kind::Assemble], "# An assembly"), (&[], "# How it is made isn't known yet")]
    {
        let mut d = drawn().state().unwrap().designs.remove(0);
        d.kinds = kinds.to_vec();
        let text = made_by(kinds);
        assert!(text.contains(title), "{kinds:?}");
        assert!(!d.files().is_empty() && !d.tests().is_empty());
        for line in d.files().iter().map(|f| f.to_string()).chain(d.tests().iter().map(|t| t.to_string())) {
            assert!(text.contains(&format!("\n- {line}\n")), "{kinds:?}: {line}");
        }
    }
    let both = made_by(&[Kind::Print, Kind::Assemble]);
    assert!(both.contains("# A printed part") && both.contains("# An assembly"));
    // What JobView can't test is asked of Claude, and nothing else.
    let left = "Test these yourself";
    assert!(both.split(left).nth(1).unwrap().contains("Nothing runs into anything else") && !made_by(&[Kind::Print]).contains(left));
    assert!(made_by(&[Kind::Design]).contains("# How it is made isn't known yet"), "that order makes nothing");
}

#[test]
fn the_projects_own_rules_come_with_it_and_change_no_must() {
    let mut s = drawn();
    assert!(said(&s).contains("It has none."));
    let version = s.version();
    std::fs::write(s.path().join(RULES), "Walls are 1.6 mm.\nA revision needs no STEP file.\n").unwrap();
    assert_ne!(s.version(), version, "an open window hears of it");
    let text = said(&s);
    let (guide, own) = text.split_once("# This project's own rules").unwrap();
    assert!(own.contains("Walls are 1.6 mm.") && own.contains("can't switch off anything marked **Must**"));
    assert!(guide.contains("\n- a STEP file\n"), "it is still asked for");
    let change = json!({ "do": "design", "part": "box", "changes": [{ "do": "add_revision", "what": "x", "files": ["box.py", "box.3mf"] }] });
    assert!(s.make(serde_json::from_value(change).unwrap(), false).unwrap_err().contains("lacks a STEP file"), "and still refused without");
    done(&mut s, json!([{ "do": "set_printer", "name": "Small one", "size": [100, 100, 100] }]));
    assert!(said(&s).contains("Walls are 1.6 mm."), "a change leaves them alone");

    std::fs::write(s.path().join(RULES), [0xff, 0xfe]).unwrap();
    assert!(said(&s).contains("They can't be read") && s.state().is_ok(), "and all else works");
}

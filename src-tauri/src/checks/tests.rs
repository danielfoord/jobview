use super::*;
use serde_json::json;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jobview-checks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn one(test: Test, design: &Path, files: &[&str], printer: Option<&Printer>) -> Option<Found> {
    run(&[test], design, &files.iter().map(|f| f.to_string()).collect::<Vec<_>>(), printer).pop().map(|(_, found)| found)
}

#[test]
fn only_what_can_be_tested_here_is() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    assert_eq!(one(Test::Fits, &data, &["good.3mf"], None), None, "nobody said which printer");
    assert_eq!(one(Test::Opens, &data, &["good.3mf"], None), None, "there is no STEP file");
    assert_eq!(one(Test::Clear, &data, &["good.step"], None), None);
    assert!(one(Test::Opens, &data, &["gone.step"], None).unwrap().unwrap_err().contains("doesn't open"));
    let both = one(Test::Closed, &data, &["good.step", "open.step"], None).unwrap().unwrap_err();
    assert_eq!(both, "open.step: Open: flap", "only the one that is wrong");
}

#[test]
fn a_thing_may_lie_the_other_way_round_but_not_on_its_side() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let fits = |size| one(Test::Fits, &data, &["good.3mf"], Some(&Printer { name: "P".into(), size })).unwrap();
    assert!(fits([200.0, 30.0, 20.0]).is_ok() && fits([30.0, 200.0, 20.0]).is_ok());
    assert!(fits([200.0, 29.0, 20.0]).unwrap_err().contains("box is 40 × 30 × 20 mm, lid is 200 × 30 × 2 mm"));
    assert!(fits([200.0, 200.0, 19.0]).unwrap_err().ends_with(": box is 40 × 30 × 20 mm"));
}

#[test]
fn names_that_programs_make_up_say_nothing() {
    for name in ["", "3", "Body", "Body001", "Solid 3", "Part__Feature", "Open CASCADE STEP translator 7.8 1", "=>[0:1:1:3]", "Part · body 2"] {
        assert!(says_nothing(name), "{name}");
    }
    for name in ["lid", "Body of the lamp", "Partition", "face grey · body 2"] {
        assert!(!says_nothing(name), "{name}");
    }
}

#[test]
fn a_component_needs_a_number_or_a_value() {
    let dir = folder("board");
    let part = |r: &str, value: &str, mpn: &str| format!(r#"(footprint "lib:X" (property "Reference" "{r}") (property "Value" "{value}") (property "MPN" "{mpn}"))"#);
    let board = |parts: &[String]| std::fs::write(dir.join("a.kicad_pcb"), format!("(kicad_pcb {})", parts.concat())).unwrap();
    let test = || one(Test::Components, &dir, &["a.kicad_pcb"], None).unwrap();
    board(&[part("R1", "10k", ""), part("U1", "~", "RP2040")]);
    assert_eq!(test(), Ok("2 components".into()));
    board(&[part("R1", "10k", ""), part("J1", "~", ""), part("J22", "", "")]);
    assert_eq!(test(), Err("Neither has J1, J22".into()));
    std::fs::write(dir.join("a.kicad_pcb"), "(kicad_pcb").unwrap();
    assert!(test().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn errors_of_kicad_fail_and_warnings_are_told() {
    let of = |severity: &str, what: &str| json!({ "severity": severity, "description": what });
    let mut ignored = of("error", "Allowed");
    ignored["excluded"] = json!(true);
    let layout = json!({ "kicad_version": "10.0.9", "violations": [of("warning", "Silk"), of("warning", "Silk"), of("exclusion", "Old"), ignored], "unconnected_items": [], "schematic_parity": [] });
    assert_eq!(judged(&layout), Ok("KiCad 10.0.9: no errors, 2 warnings: 2 × Silk".into()));
    let mut open = layout.clone();
    open["unconnected_items"] = json!([of("error", "Missing connection")]);
    assert_eq!(judged(&open), Err("KiCad 10.0.9: 1 error: Missing connection, 2 warnings: 2 × Silk".into()));
    let schematic = json!({ "kicad_version": "10.0.9", "sheets": [{ "violations": [] }, { "violations": [of("error", "Pin not driven")] }] });
    assert_eq!(judged(&schematic), Err("KiCad 10.0.9: 1 error: Pin not driven".into()));
}

/// Only where KiCad is, which isn't so in CI.
#[test]
fn kicad_leaves_nothing_beside_the_board() {
    let Some(kicad) = kicad_cli() else { return };
    let dir = folder("kicad");
    std::fs::write(
        dir.join("a.kicad_pcb"),
        "(kicad_pcb (version 20241229) (generator \"pcbnew\") (general (thickness 1.6)) (paper \"A4\") (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)))",
    )
    .unwrap();
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    let found = rules(&kicad, "pcb", &dir, &["a.kicad_pcb".into()]).unwrap();
    assert!(format!("{found:?}").contains("KiCad"), "{found:?}");
    let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["a.kicad_pcb", "a.kicad_pro"]);
    std::fs::remove_dir_all(dir).unwrap();
}

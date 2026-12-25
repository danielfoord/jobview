//! Each rule of docs/domain-model.md, with a project that breaks only that one.

mod common;

use common::Repository;

const PARTS: &str = "work/parts.toml";

fn order(n: u32) -> String {
    format!("work/orders/WO-{n:03}.toml")
}

/// What is said about the project after a change. All of it is only pointed out.
fn told(change: impl Fn(&Repository)) -> Vec<String> {
    let r = Repository::new();
    change(&r);
    let state = r.state();
    assert!(state.problems.iter().all(|p| p.soft && !p.todo.is_empty() && p.part.is_some() != p.order.is_some()), "{:?}", state.problems);
    state.problems.into_iter().map(|p| p.text).collect()
}

fn part(r: &Repository, text: &str) {
    r.change(PARTS, "[[parts]]", &format!("[[parts]]\n{text}\n\n[[parts]]"));
}

#[test]
fn the_project_breaks_none() {
    assert_eq!(told(|_| ()), [""; 0]);
}

#[test]
fn rule_3_a_made_part_has_an_order_and_a_bought_one_has_none() {
    let made = told(|r| part(r, "key = \"lamp\"\nname = \"Lamp\"\nmade = true\ntrial = true\ncategory = \"Prints\""));
    assert_eq!(made, ["No works order makes Lamp."]);
    let bought = told(|r| r.change(PARTS, "name = \"Computer\"\nmade = true", "name = \"Computer\""));
    assert_eq!(bought, ["Computer is a part to buy, but WO-017 Computer makes it."]);
}

#[test]
fn rule_4_a_part_is_taken_unless_it_is_a_trial_piece() {
    let bought = "key = \"lamp\"\nname = \"Lamp\"\ncategory = \"Tools\"";
    assert_eq!(told(|r| part(r, bought)), ["No works order takes Lamp, so it isn't on the buying list."]);
    assert_eq!(told(|r| part(r, &format!("{bought}\nretired = true"))), [""; 0]);
    assert_eq!(told(|r| r.change(PARTS, "category = \"Trial pieces\"\ntrial = true", "category = \"Trial pieces\"")), ["No works order takes A button to try."]);
}

#[test]
fn rule_5_an_assembly_is_listed_after_what_goes_into_it() {
    let r = Repository::new();
    // The whole thing takes the shelf, whose order gets a higher number than its own.
    std::fs::rename(r.0.join(order(15)), r.0.join(order(21))).unwrap();
    let state = r.state();
    let place = |key: &str| state.orders.iter().position(|o| o.order.key == key).unwrap();
    assert!(place("WO-021") < place("WO-019"), "without `after`");
    assert!(place("WO-016") < place("WO-017"), "the others stay by number");
}

#[test]
fn in_a_part_what_is_made_comes_before_what_is_bought() {
    let r = Repository::new();
    r.change(&order(14), "[parts]\n", "[parts]\nmouse = 1\n");
    let state = r.state();
    let made = |key: &str| state.parts.iter().find(|i| i.part.key == key).unwrap().part.made;
    let lines: Vec<_> = state.lines.iter().filter(|l| l.parent == "panel").map(|l| made(&l.child)).collect();
    assert!(lines.contains(&true) && lines.contains(&false) && lines.is_sorted_by(|a, b| a >= b), "{lines:?}");
}

#[test]
fn rule_6_one_order_for_one_print_file() {
    assert_eq!(told(|r| r.change(&order(13), "after = [\"WO-012\"]\n", "")), ["WO-012 Knobs, 1 of 2 and WO-013 Knobs, 2 of 2 print the same file."]);
    // The first is tried before the second, if only through another order.
    let through = |r: &Repository| {
        r.change(&order(13), "WO-012", "WO-002");
        r.change(&order(2), "kind =", "after = [\"WO-012\"]\nkind =");
    };
    assert_eq!(told(through), [""; 0]);
    let other = |r: &Repository| {
        r.change(&order(11), "print-1-face", "print-2-knobs");
        r.change(PARTS, "print-1-face", "print-2-knobs");
    };
    assert_eq!(
        told(other),
        [
            "WO-011 Faces, two and WO-012 Knobs, 1 of 2 print the same file, but make different parts.",
            "WO-011 Faces, two and WO-013 Knobs, 2 of 2 print the same file, but make different parts."
        ]
    );
    assert_eq!(told(|r| r.change(&order(11), "file = \"panel/print-1-face.3mf\"\n", "")), ["WO-011 Faces, two is a print, but has no print file."]);
}

#[test]
fn rule_7_a_print_takes_filament_of_one_material() {
    let screw = |r: &Repository| r.change(&order(11), "[parts]\n", "[parts]\nmouse = 1\n");
    assert_eq!(told(screw), ["WO-011 Faces, two is a print, but takes Mouse, which isn't marked as filament."]);
    // A tool, or something to try it on, isn't used up.
    assert_eq!(told(|r| r.change(&order(11), "[parts]\n", "[needs]\nmouse = 1\n\n[parts]\n")), [""; 0]);
    let second = |material: &str| {
        told(|r| {
            part(r, &format!("key = \"white\"\nname = \"White\"\ncategory = \"Material\"\nmaterial = \"{material}\""));
            r.change(&order(11), "[parts]\n", "[parts]\nwhite = 5\n");
        })
    };
    assert_eq!(second("PETG"), ["WO-011 Faces, two prints with more than one material: PETG, PLA."]);
    assert_eq!(second("pla"), [""; 0], "another colour is fine");
}

#[test]
fn rule_8_a_print_has_its_print_file_and_a_step_file_with_names() {
    let file = told(|r| r.change(PARTS, "{ file = \"panel/print-1-face.3mf\" }, ", ""));
    assert_eq!(file, ["Face of a panel is printed from panel/print-1-face.3mf, which isn't one of its design files."]);
    let names = told(|r| r.change(PARTS, ", parts = [\"face\"]", ""));
    assert_eq!(names, ["Face of a panel has no STEP file that names what is printed, so nothing leads from the design to it."]);
    let wrong = told(|r| r.change(PARTS, "parts = [\"face\"]", "parts = [\"front\"]"));
    assert_eq!(wrong, ["Face of a panel is “front” in panel/panel.step, but nothing there is called that."]);
    // The file is read again once it has changed.
    let r = Repository::new();
    assert!(r.state().problems.is_empty());
    r.write("panel/panel.step", "#1=PRODUCT('knob','knob','',());");
    assert_eq!(r.state().problems.len(), 1);
}

#[test]
fn rule_9_a_board_is_one_bare_board_and_components() {
    assert_eq!(told(|r| r.change(PARTS, "bare_board = true\n", "")), ["WO-010 Main board solders components, but takes no bare board."]);
    let two = told(|r| r.change(&order(8), "[parts]\n", "[parts]\npcb-usb = 1\n"));
    assert_eq!(two, ["WO-008 Sensor board takes more than one bare board: Circuit board: USB, Circuit board: sensor."]);
    let made = told(|r| r.change(&order(8), "[parts]\n", "[parts]\nknob = 0.001\n"));
    assert!(made.iter().any(|t| t == "WO-008 Sensor board solders components, but takes Knob, which is made."), "{made:?}");
}

#[test]
fn rule_10_a_board_has_its_kicad_board() {
    let gone = told(|r| std::fs::remove_file(r.0.join("boards/usb.kicad_pcb")).unwrap());
    assert_eq!(gone, ["USB board has no KiCad board among its design files."]);
}

/// The sensor board takes a TH-1 and a CON-4, which has no part number on the board.
const SENSOR: [&str; 4] = ["U1", "Weather", "lib:TH", "th-1"];
const PLUG: [&str; 4] = ["J1", "TO MAIN", "lib:Plug_4", ""];
const FITS_PLUG: &str = "mpn = \"CON-4\"\nfits = [{ footprint = \"lib:Plug_4\" }]";

fn plug_fits(r: &Repository) {
    r.change(PARTS, "mpn = \"CON-4\"", FITS_PLUG);
}

#[test]
fn rule_10_what_is_on_a_board_is_known() {
    let on = |on: &[[&str; 4]]| {
        told(|r| {
            plug_fits(r);
            r.board("sensor", on);
        })
    };
    assert_eq!(on(&[SENSOR, PLUG]), [""; 0]);
    let r10 = |n: &'static str| [n, "10k", "lib:R_0603", ""];
    assert_eq!(on(&[SENSOR, PLUG, r10("R10"), r10("R2")]), ["Sensor board has components that are no part on the list: R2, R10 (10k, lib:R_0603)."]);
    assert_eq!(
        told(|r| r.board("sensor", &[SENSOR, PLUG])),
        ["Sensor board has components that are no part on the list: J1 (TO MAIN, lib:Plug_4)."],
        "and not that it takes a plug too many"
    );
    let two = told(|r| {
        plug_fits(r);
        r.change(PARTS, "mpn = \"USB-C\"", "mpn = \"USB-C\"\nfits = [{ footprint = \"lib:Plug_4\" }]");
        r.board("sensor", &[SENSOR, PLUG]);
    });
    assert_eq!(two, ["On Sensor board, J1 can be Connector: 4-way or USB socket."]);
    // The value decides, if a part names it.
    let r = Repository::new();
    plug_fits(&r);
    r.change(PARTS, "mpn = \"USB-C\"", "mpn = \"USB-C\"\nfits = [{ value = \"USB\", footprint = \"lib:Plug_4\" }]");
    r.board("sensor", &[SENSOR, PLUG, ["J2", "USB", "lib:Plug_4", ""]]);
    let state = r.state();
    let board = state.parts.iter().find(|i| i.part.key == "sensor-board").unwrap().on_board.as_ref().unwrap();
    assert_eq!(
        board.iter().map(|b| (b.references.join("+"), b.parts.join("+"))).collect::<Vec<_>>(),
        [("J1", "CON-4"), ("J2", "USB-C"), ("U1", "TH-1")].map(|(a, b)| (a.into(), b.into()))
    );
}

#[test]
fn rule_10_an_order_takes_what_is_on_its_boards() {
    let on = |quantity: &str, on: &[[&str; 4]]| {
        told(|r| {
            plug_fits(r);
            r.change(&order(8), "[parts]", &format!("quantity = {quantity}\n\n[parts]"));
            r.board("sensor", on);
        })
    };
    let says = |all: &[String], text: &str| assert!(all.iter().any(|t| t == text), "{all:?}");
    says(&on("1", &[SENSOR, PLUG, ["U2", "Weather", "lib:TH", "TH-1"]]), "WO-008 Sensor board doesn't take what the board has: 1 of Sensor: rain and warmth, not 2.");
    says(&on("3", &[SENSOR, PLUG]), "WO-008 Sensor board doesn't take what its 3 boards have: 1 of Connector: 4-way, not 3; 1 of Sensor: rain and warmth, not 3.");
    says(&on("1", &[PLUG]), "WO-008 Sensor board doesn't take what the board has: 1 of Sensor: rain and warmth, not 0.");
}

#[test]
fn rule_11_a_decision_a_design_and_a_check_make_and_use_nothing() {
    assert_eq!(
        told(|r| r.change(&order(20), "[needs]\n", "[parts]\nmouse = 1\n\n[needs]\n")),
        ["WO-020 First light is of the kind check, which uses nothing up, but it takes Mouse."]
    );
    let makes = told(|r| r.change(&order(5), "kind = \"assemble\"", "kind = \"design\""));
    assert_eq!(makes[0], "WO-005 Try a button is of the kind design, which makes nothing, but it makes A button to try.");
    let nothing = told(|r| r.change(&order(20), "kind = \"check\"", "kind = \"assemble\""));
    assert_eq!(nothing, ["WO-020 First light puts something together, but doesn't say what it makes."]);
}

#[test]
fn what_isnt_designed_yet_needs_no_files() {
    let held = told(|r| {
        r.change(&order(11), "file = \"panel/print-1-face.3mf\"\n", "hold = \"No design yet.\"\n");
        r.change(PARTS, "design_files = [{ file = \"panel/print-1-face.3mf\" }, { file = \"panel/panel.step\", parts = [\"face\"] }]\n", "");
    });
    assert_eq!(held, [""; 0]);
}

#[test]
fn a_file_of_an_order_that_isnt_there_is_named_once() {
    let r = Repository::new();
    std::fs::remove_file(r.0.join("desk/cut-list.csv")).unwrap();
    std::fs::remove_file(r.0.join("panel/print-1-face.3mf")).unwrap();
    let texts: Vec<_> = r.state().problems.into_iter().map(|p| p.text).collect();
    assert_eq!(texts, ["The file panel/print-1-face.3mf of Face of a panel isn't there.", "The file desk/cut-list.csv of WO-018 Frame of the desk isn't there."]);
}

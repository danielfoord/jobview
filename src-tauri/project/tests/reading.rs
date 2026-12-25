//! Reading the made-up project as StepView and BoardView do: with this library alone.

mod common;

use common::Repository;
use jobview_project::{Component, Find, PartState, Wait, near, read};

#[test]
fn a_file_of_the_design_leads_to_its_project() {
    let r = Repository::new();
    let project = Some(r.0.join("work"));
    assert_eq!(near(&r.0.join("panel/panel.step")), project, "beside the project");
    assert_eq!(near(&r.0.join("work/orders/WO-001.toml")), project, "in the project");
    r.write("other/jobview.toml", "");
    assert_eq!(near(&r.0.join("panel/panel.step")), None, "which of the two?");
}

#[test]
fn the_state_says_what_waits_and_what_is_wrong() {
    let r = Repository::new();
    let state = r.state();
    assert_eq!((state.name.as_str(), state.orders.len()), ("Garden observatory", 20));
    assert!(state.orders.iter().any(|o| o.waits.iter().any(|w| matches!(w, Wait::Part { .. }))));
    assert!(state.problems.is_empty(), "{:?}", state.problems);
    r.change("work/parts.toml", "key = \"knob\"", "key = \"handle\"");
    assert!(r.state().problems.iter().any(|p| p.text.contains("makes `knob`, which isn't in the parts list")));
    r.change("work/parts.toml", "key = \"handle\"", "key = 5");
    assert!(read(&r.0.join("work")).unwrap_err().starts_with("parts.toml, line "));
}

#[test]
fn a_component_is_the_part_with_its_number_or_its_value_and_footprint() {
    let r = Repository::new();
    r.change("work/parts.toml", "key = \"Resistor 330 Ω, 0603\"", "key = \"Resistor 330 Ω, 0603\"\nfits = [{ value = \"330\", footprint = \"lib:R_0603\" }]");
    r.board("sensor", &[["U1", "Weather", "lib:TH", "TH-1"], ["R1", "330", "lib:R_0603", ""], ["R2", "330", "lib:R_0603", ""], ["X1", "?", "lib:X", ""]]);
    let state = r.state();
    let is = |value: &str, footprint: &str, mpn: &str| {
        let c = Component { reference: "X".into(), value: value.into(), footprint: footprint.into(), mpn: mpn.into() };
        state.part_on_board(&c).map(|i| i.part.key.clone())
    };
    assert_eq!(is("Weather", "lib:TH", "TH-1").as_deref(), Some("TH-1"));
    assert_eq!(is("330", "lib:R_0603", "").as_deref(), Some("Resistor 330 Ω, 0603"));
    assert_eq!(is("330", "lib:R_0603", "ANY-330R").as_deref(), Some("Resistor 330 Ω, 0603"), "who made it doesn't matter");
    assert_eq!([is("330", "lib:R_0402", ""), is("10k", "lib:R_0603", ""), is("", "lib:X", "")], [None, None, None]);
    let board = state.parts.iter().find(|i| i.part.key == "sensor-board").unwrap().on_board.as_ref().unwrap();
    let all: Vec<_> = board.iter().map(|b| (b.references.join("+"), b.parts.first().map(String::as_str))).collect();
    assert_eq!(all, [("R1+R2".into(), Some("Resistor 330 Ω, 0603")), ("U1".into(), Some("TH-1")), ("X1".to_string(), None)]);
    // A file that is only half written says nothing.
    r.write("boards/sensor.kicad_pcb", "(kicad_pcb (footprint \"lib:X\"");
    let state = r.state();
    assert!(state.parts.iter().all(|i| i.on_board.is_none()) && state.problems.is_empty());
}

#[test]
fn a_body_is_the_print_rather_than_the_whole_panel() {
    let r = Repository::new();
    assert_eq!(r.part_of("panel/panel.step", "face").as_deref(), Some("face"));
    assert_eq!(r.part_of("panel/panel.step", "face left").as_deref(), Some("face"), "it starts with the name");
    assert_eq!(r.part_of("panel/panel.step", "circuit board").as_deref(), Some("panel"), "no part of it names that");
    assert_eq!(r.part_of("panel/print-1-face.3mf", "anything").as_deref(), Some("face"));
    assert_eq!(r.part_of("desk/other.step", "face"), None, "not a file of the design");
    // Even if the whole panel names the body more exactly.
    r.change("work/parts.toml", "design_files = [{ file = \"panel/panel.step\" }]", "design_files = [{ file = \"panel/panel.step\", parts = [\"face left\"] }]");
    assert_eq!(r.part_of("panel/panel.step", "face left").as_deref(), Some("face"));
    assert_eq!(r.part_of("panel/panel.step", "circuit board"), None);
}

#[test]
fn of_two_parts_side_by_side_the_longer_name_wins() {
    let r = Repository::new();
    r.change("work/parts.toml", "{ file = \"panel/panel.step\", parts = [\"knob\"] }", "{ file = \"panel/panel.step\", parts = [\"face knob\"] }");
    assert_eq!(r.part_of("panel/panel.step", "face knob 2").as_deref(), Some("knob"));
    assert_eq!(r.part_of("panel/panel.step", "face").as_deref(), Some("face"));
    r.change("work/parts.toml", "key = \"knob\"", "key = \"knob\"\nretired = true");
    assert_eq!(r.part_of("panel/panel.step", "face knob 2").as_deref(), Some("face"), "a retired part is none");
}

#[test]
fn a_print_file_leads_to_its_works_order() {
    let r = Repository::new();
    let state = r.state();
    assert_eq!(state.order_of(&r.0.join("panel/print-1-face.3mf")).map(|o| o.order.key.as_str()), Some("WO-011"));
    assert!(state.order_of(&r.0.join("desk/frame.step")).is_none());
}

#[test]
fn a_made_part_is_as_far_as_its_works_orders() {
    let r = Repository::new();
    assert_eq!(r.progress("face"), Some(PartState::ToMake));
    r.change("work/orders/WO-011.toml", "stage =", "status = \"started\"\nstage =");
    assert_eq!(r.progress("face"), Some(PartState::BeingMade));
    r.change("work/orders/WO-011.toml", "\"started\"", "\"done\"");
    assert_eq!(r.progress("face"), Some(PartState::Made));
    // Another order makes more of them.
    r.write("work/orders/WO-021.toml", "name = \"More\"\nstage = \"Prints\"\nmakes = \"face\"\n");
    assert_eq!(r.progress("face"), Some(PartState::BeingMade));
}

#[test]
fn a_bought_part_is_to_buy_until_all_of_it_is_bought() {
    let r = Repository::new();
    let needed = r.state().parts.iter().find(|i| i.part.key == "screen").unwrap().needed;
    assert_eq!(r.progress("screen"), Some(PartState::ToBuy));
    let buy = |came: &str| r.write("work/purchases.toml", &format!("[[purchases]]\npart = \"screen\"\nquantity = {needed}\nordered_on = \"2026-12-01\"\n{came}"));
    buy("");
    assert_eq!(r.progress("screen"), Some(PartState::OnTheWay));
    buy("arrived_on = \"2026-12-03\"");
    assert_eq!(r.progress("screen"), Some(PartState::Here));
    r.change("work/parts.toml", "[[parts]]", "[[parts]]\nkey = \"spare\"\nname = \"Spare\"\ncategory = \"Fixings\"\n\n[[parts]]");
    assert_eq!(r.progress("spare"), None, "nothing takes it");
}

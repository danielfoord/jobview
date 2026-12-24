//! Reading the made-up project as StepView and BoardView do: with this library alone.

use jobview_project::{PartState, State, Wait, near, read};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A repository with the observatory in a folder, and files of its design. Gone at the end of a test.
struct Repository(PathBuf);

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repository {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let all = Self(std::env::temp_dir().join(format!("jobview-project-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))));
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/observatory");
        fs::create_dir_all(all.0.join(".git")).unwrap();
        for file in ["jobview.toml", "parts.toml"] {
            all.write(&format!("work/{file}"), &fs::read_to_string(from.join(file)).unwrap());
        }
        for order in fs::read_dir(from.join("orders")).unwrap().flatten() {
            all.write(&format!("work/orders/{}", order.file_name().to_string_lossy()), &fs::read_to_string(order.path()).unwrap());
        }
        for file in ["panel/panel.step", "panel/print-1-face.3mf", "panel/print-2-knobs.3mf", "desk/frame.step"] {
            all.write(file, "");
        }
        all
    }

    fn write(&self, name: &str, text: &str) {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn change(&self, name: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.0.join(name)).unwrap().replace("\r\n", "\n");
        assert!(text.contains(from), "{name} has no {from}");
        self.write(name, &text.replacen(from, to, 1));
    }

    fn state(&self) -> State {
        read(&self.0.join("work")).unwrap()
    }

    fn part_of(&self, file: &str, name: &str) -> Option<String> {
        self.state().part_of(&self.0.join(file), name).map(|i| i.item.key.clone())
    }

    fn progress(&self, part: &str) -> Option<PartState> {
        let state = self.state();
        state.progress(state.items.iter().find(|i| i.item.key == part).unwrap())
    }
}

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
    assert!(state.problems.iter().all(|p| p.text.starts_with("The model file")), "{:?}", state.problems);
    r.change("work/parts.toml", "key = \"knob\"", "key = \"handle\"");
    assert!(r.state().problems.iter().any(|p| p.text.contains("makes `knob`, which isn't in the parts list")));
    r.change("work/parts.toml", "key = \"handle\"", "key = 5");
    assert!(read(&r.0.join("work")).unwrap_err().starts_with("parts.toml, line "));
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
    r.change("work/parts.toml", "design_files = [{ file = \"panel/print-2-knobs.3mf\" }]", "design_files = [{ file = \"panel/panel.step\", parts = [\"face knob\"] }]");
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
    let needed = r.state().items.iter().find(|i| i.item.key == "screen").unwrap().needed;
    assert_eq!(r.progress("screen"), Some(PartState::ToBuy));
    let buy = |came: &str| r.write("work/purchases.toml", &format!("[[purchases]]\npart = \"screen\"\nquantity = {needed}\nordered_on = \"2026-12-01\"\n{came}"));
    buy("");
    assert_eq!(r.progress("screen"), Some(PartState::OnTheWay));
    buy("arrived_on = \"2026-12-03\"");
    assert_eq!(r.progress("screen"), Some(PartState::Here));
    r.change("work/parts.toml", "[[parts]]", "[[parts]]\nkey = \"spare\"\nname = \"Spare\"\ncategory = \"Fixings\"\n\n[[parts]]");
    assert_eq!(r.progress("spare"), None, "nothing takes it");
}

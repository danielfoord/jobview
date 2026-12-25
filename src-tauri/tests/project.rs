//! A made-up project, through the project's files and to the end of the build.

mod common;

use common::{Kept, part, project, store, wo};
use jobview_lib::project::Project;
use jobview_lib::project::{Bought, Change, State, Status, Wait};
use jobview_lib::spreadsheets::export;
use jobview_lib::store::Store;

const DAY: &str = "2027-01-05";

/// Without the orders that wait for a design: nothing in the app can finish that.
fn designed() -> Project {
    let mut p = project();
    p.orders.iter_mut().for_each(|o| o.hold.clear());
    p
}

fn status(s: &State, key: &str) -> Status {
    s.orders.iter().find(|o| o.order.key == wo(key)).unwrap().status
}

fn buy(key: &str, packs: f64, paid: Option<f64>, arrived: bool) -> Change {
    Change::Buy { lines: vec![Bought { part: key.into(), packs, paid, shop: String::new() }], date: DAY.into(), arrived }
}

fn finish(s: &mut Kept, key: &str) -> State {
    let now = s.change(Change::Start { order: key.into() }).unwrap();
    let steps = now.orders.iter().find(|o| o.order.key == key).unwrap().order.steps.clone();
    for step in steps {
        s.change(Change::Step { order: key.into(), step: step.text, done: true }).unwrap();
    }
    s.change(Change::Finish { order: key.into() }).unwrap()
}

#[test]
fn nothing_is_wrong_with_the_project() {
    let s = store(&project()).state().unwrap();
    // Its design isn't there.
    assert!(s.problems.len() == 1 && s.problems[0].text.contains("files of the design"), "{:?}", s.problems);
}

#[test]
fn quantities_are_those_of_every_order_together() {
    let s = store(&project()).state().unwrap();
    // On what is kept, then on the trial piece.
    for (key, kept, trial) in
        [("LED-W", 12.0, 2.0), ("SW-6", 8.0, 1.0), ("Resistor 330 Ω, 0603", 30.0, 2.0), ("ENC-24", 2.0, 0.0), ("CON-4", 4.0, 0.0), ("pla-black", 400.0, 0.0), ("screen", 3.0, 0.0)]
    {
        assert_eq!(part(&s, key).needed, kept + trial, "{key}");
    }
    // Five in a pack, and thirds of a length.
    assert_eq!((part(&s, "pcb-usb").packs_to_buy, part(&s, "SW-6").packs_to_buy, part(&s, "timber").packs_to_buy), (1.0, 2.0, 3.0));
    // One roll does for every order.
    assert_eq!(part(&s, "tape-05").needed, 1.0);
}

#[test]
fn what_is_still_to_buy_costs_whole_packs_and_counts_what_has_no_price() {
    let s = store(&project()).state().unwrap();
    // Computer, sensor board, USB boards, main board, frame and prints, in packs.
    let all =
        420.0 + 899.5 + 310.25 + 2.0 * 95.0 + 3.0 * 180.0 + 14.0 * 0.35 + 2.0 * 0.12 + 2.0 * 3.4 + 4.0 * 0.6 + 5.0 * 0.8 + 24.0 + 8.0 + 6.0 + 4.5 + 11.0 + 18.0 + 3.0 * 7.5 + 5.0;
    assert!((s.money.to_spend - all).abs() < 1e-9, "{} {all}", s.money.to_spend);
    let bare = ["mouse", "TH-1", "Resistor 330 Ω, 0603", "M3 × 8 mm cap screw", "hex-key"];
    assert_eq!(s.money.unpriced, bare.len(), "parts without a price must be counted, not left out");
    assert_eq!(part(&s, "observatory").cost.unpriced, bare.len() - 1, "a tool isn't part of it");
}

#[test]
fn buying_everything_and_doing_every_order_finishes_the_observatory() {
    let mut s = store(&designed());
    let mut now = s.state().unwrap();
    let mut rounds = 0;
    while now.orders.iter().any(|o| o.status != Status::Done) {
        rounds += 1;
        assert!(rounds < 60, "stuck: {:?}", now.orders.iter().filter(|o| o.status != Status::Done).map(|o| (&o.order.key, &o.waits)).collect::<Vec<_>>());
        let to_buy: Vec<_> = now.parts.iter().filter(|i| i.packs_to_buy > 0.0 && i.released).map(|i| (i.part.key.clone(), i.packs_to_buy, i.price)).collect();
        for (key, packs, price) in to_buy {
            s.change(buy(&key, packs, price.map(|p| p * packs), true)).unwrap();
        }
        now = s.state().unwrap();
        let ready: Vec<_> = now.orders.iter().filter(|o| o.status == Status::Ready).map(|o| o.order.key.clone()).collect();
        for key in ready {
            now = finish(&mut s, &key);
        }
    }
    assert_eq!(part(&now, "observatory").free, 1.0);
    assert_eq!((now.money.to_spend, now.money.unpriced), (0.0, 0));
    for i in now.parts.iter().filter(|i| i.part.made && !i.part.trial && i.part.key != "observatory") {
        assert_eq!(i.free, 0.0, "{} is left over", i.part.key);
    }
    assert!(now.parts.iter().all(|i| i.free > -1e-6));
}

#[test]
fn an_order_takes_its_parts_and_gives_them_back() {
    let mut s = store(&project());
    let parts: Vec<_> = project().orders.iter().find(|o| o.name == "Sensor board").unwrap().parts.clone().into_iter().collect();
    assert!(s.change(Change::Start { order: wo("Sensor board") }).is_err());
    for (key, _) in &parts {
        let now = s.change(buy(key, 1.0, Some(1.0), false)).unwrap();
        assert_ne!(status(&now, "Sensor board"), Status::Ready, "ordered isn't arrived");
    }
    let ids: Vec<_> = s.state().unwrap().purchases.iter().map(|p| p.id).collect();
    for id in &ids {
        s.change(Change::Arrive { ids: vec![*id], date: DAY.into() }).unwrap();
    }
    assert!(s.change(Change::Arrive { ids: vec![ids[0]], date: DAY.into() }).is_err());
    let now = s.change(Change::Start { order: wo("Sensor board") }).unwrap();
    assert_eq!(part(&now, "TH-1").free, 0.0);
    let ids: Vec<_> = now.purchases.iter().map(|p| p.id).collect();
    assert!(s.change(Change::Unbuy { id: ids[0] }).unwrap_err().contains("already used"));
    assert_eq!(s.state().unwrap().purchases.len(), ids.len(), "a refused change leaves nothing behind");
    assert_eq!(s.change(Change::Finish { order: wo("Sensor board") }).unwrap_err(), "Tick every step first.");
    let now = s.change(Change::Reopen { order: wo("Sensor board") }).unwrap();
    assert_eq!(part(&now, "TH-1").free, 1.0);
    s.change(Change::Unbuy { id: ids[0] }).unwrap();
}

#[test]
fn a_later_order_keeps_an_earlier_one_from_being_undone() {
    let mut s = store(&project());
    for key in ["Design the shelf", "Measure the site"] {
        finish(&mut s, &wo(key));
    }
    s.change(Change::Start { order: wo("Design the cover") }).unwrap();
    assert!(s.change(Change::Reopen { order: wo("Design the shelf") }).unwrap_err().contains("WO-004"));
    s.change(Change::Reopen { order: wo("Measure the site") }).unwrap();
}

#[test]
fn bad_input_is_refused() {
    let mut s = store(&project());
    for bad in [buy("gpu", 0.0, None, true), buy("gpu", f64::NAN, None, true), buy("gpu", 1.0, Some(-1.0), true), buy("panel", 1.0, None, true), buy("nothing", 1.0, None, true)] {
        assert!(s.change(bad).is_err());
    }
    let dated = |date: &str| Change::Buy { lines: vec![Bought { part: "gpu".into(), packs: 1.0, paid: None, shop: String::new() }], date: date.into(), arrived: true };
    assert!(s.change(dated("2027-02-30")).is_err());
    assert!(s.change(dated("now")).is_err());
    assert!(s.change(Change::Price { part: "gpu".into(), price: None, shop: String::new(), url: "javascript:alert(1)".into() }).is_err());
    assert!(s.change(Change::Step { order: wo("Ask about the dome"), step: "Ask".into(), done: true }).is_err());
    assert!(s.state().unwrap().purchases.is_empty());
}

#[test]
fn it_says_what_an_order_waits_for() {
    let s = store(&project()).state().unwrap();
    let waits = |k: &str| &s.orders.iter().find(|o| o.order.key == wo(k)).unwrap().waits;
    assert!(waits("Try a lit knob").iter().any(|w| matches!(w, Wait::Hold { .. })));
    assert!(waits("Release the main board").contains(&Wait::Order { order: wo("Try a button") }));
    assert!(waits("USB boards, five").contains(&Wait::Part { part: "pcb-usb".into(), short: 5.0, coming: 0.0 }));
    assert_eq!(status(&s, "Measure the site"), Status::Ready);
}

#[test]
fn it_survives_a_restart() {
    let mut s = store(&project());
    s.change(buy("cpu", 1.0, Some(338.99), false)).unwrap();
    let again = Store::open(s.path(), &s.1.join("elsewhere")).unwrap().state().unwrap();
    assert_eq!((again.purchases.len(), again.money.spent, again.orders.len()), (1, 338.99, project().orders.len()));
}

#[test]
fn spreadsheets_have_every_row() {
    let s = store(&project()).state().unwrap();
    let read = |what: &str| csv::Reader::from_reader(export(&s, what).unwrap().as_bytes()).records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(read("buying").len(), s.parts.iter().filter(|i| !i.part.made).count());
    assert_eq!(read("orders").len(), s.orders.len());
    let bom = read("bom");
    assert_eq!(&bom[0][1], "Garden observatory, complete");
    let leds: f64 = bom.iter().filter(|r| &r[2] == "LED-W").map(|r| r[4].parse::<f64>().unwrap()).sum();
    assert_eq!(leds, 14.0);
    assert!(export(&s, "secrets").is_err());
}

#[test]
fn several_purchases_are_recorded_together_or_not_at_all() {
    let mut s = store(&project());
    let line = |part: &str, packs: f64| Bought { part: part.into(), packs, paid: Some(10.0), shop: "Shop".into() };
    let buy = |lines| Change::Buy { lines, date: DAY.into(), arrived: false };
    assert!(s.change(buy(vec![line("gpu", 1.0), line("cpu", 0.0)])).unwrap_err().contains("Processor"));
    assert!(s.change(buy(vec![])).is_err());
    assert!(s.state().unwrap().purchases.is_empty());
    let now = s.change(buy(vec![line("gpu", 1.0), line("cpu", 1.0)])).unwrap();
    assert_eq!((now.purchases.len(), now.money.spent), (2, 20.0));
    let ids: Vec<_> = now.purchases.iter().map(|p| p.id).collect();
    assert!(s.change(Change::Arrive { ids: vec![ids[0], 99], date: DAY.into() }).is_err());
    assert_eq!(part(&s.state().unwrap(), "gpu").arrived, 0.0);
    let now = s.change(Change::Arrive { ids, date: DAY.into() }).unwrap();
    assert_eq!((part(&now, "gpu").arrived, part(&now, "cpu").arrived), (1.0, 1.0));
}

#[test]
fn what_is_not_designed_has_no_known_cost() {
    let s = store(&project()).state().unwrap();
    let cost = |k: &str| part(&s, k).cost;
    assert_eq!((cost("shelf").known, cost("shelf").undesigned), (0.0, 1));
    assert_eq!(cost("observatory").undesigned, 2, "the shelf and the cover");
    assert_eq!(cost("panel").undesigned, 0);
    assert_eq!(s.money.undesigned, 3, "and the trial of a lit knob");
}

/// A folder of its own, gone again at the end.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("jobview-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
    fn file(&self, name: &str, text: &str) -> String {
        let file = self.0.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const STL: &str = "solid s\nfacet\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 2 3\nendloop\nendfacet\nendsolid";

#[test]
fn a_model_of_ones_own_is_a_copy() {
    let dir = Folder::new("own");
    let source = dir.file("in/Mouse v2.STL", STL);
    let add = |part: &str, path: &str| Change::AddModel { part: part.into(), path: path.into() };
    let mut s = store(&project());
    for (key, path) in [("mouse", dir.file("notes.txt", "")), ("nothing", source.clone()), ("mouse", "/nowhere/x.stl".into())] {
        assert!(s.change(add(key, &path)).is_err(), "{key} {path}");
    }
    let now = s.change(add("mouse", &source)).unwrap();
    let m = &part(&now, "mouse").models[0];
    assert_eq!(m.name, "Mouse v2.STL");
    std::fs::remove_file(&source).unwrap();
    let copy = m.path.clone().unwrap();
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), STL);
    let mouse = jobview_lib::store::ModelOf::Part { part: "mouse".into(), n: 0 };
    assert!(jobview_lib::stepview::mesh(&s.model(&mouse).unwrap()).unwrap().starts_with(b"STPV"));

    s.change(Change::RemoveModel { id: m.id.unwrap() }).unwrap();
    assert!(!std::path::Path::new(&copy).exists());
    assert!(s.model(&mouse).is_err());
    assert!(s.change(Change::RemoveModel { id: m.id.unwrap() }).is_err());
}

#[test]
fn the_designs_models_are_read_beside_the_project() {
    let s = store(&project());
    assert!(part(&s.state().unwrap(), "face").models.iter().all(|m| m.path.is_none()));
    for (file, text) in [(".git", "gitdir: elsewhere"), ("panel/print-1-face.3mf", "")] {
        let file = s.1.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let now = s.state().unwrap();
    let models = &part(&now, "face").models;
    assert!(models[0].path.as_ref().unwrap().ends_with("print-1-face.3mf"));
    assert_eq!(models[1].parts, ["face"]);
    assert_eq!(models[1].path, None, "that file isn't there");
}

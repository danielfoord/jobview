//! The CJ4 plan, through the database and to the end of the build.

use jobview_lib::plan::Snapshot;
use jobview_lib::store::{Change, ItemView, State, Status, Store, Wait, copy, export};

const DAY: &str = "2027-01-05";

fn project() -> Snapshot {
    jobview_lib::project().unwrap()
}

/// Without the orders that wait for a design: nothing in the app can finish that.
fn designed() -> Snapshot {
    let mut p = project();
    p.orders.iter_mut().for_each(|o| o.hold.clear());
    p
}

fn store(plan: &Snapshot) -> Store {
    let mut s = Store::in_memory().unwrap();
    assert!(s.load(plan).unwrap());
    s
}

fn item<'a>(s: &'a State, key: &str) -> &'a ItemView {
    s.items.iter().find(|i| i.item.key == key).unwrap_or_else(|| panic!("no {key}"))
}

fn status(s: &State, key: &str) -> Status {
    s.orders.iter().find(|o| o.order.key == key).unwrap().status
}

fn buy(key: &str, packs: f64, paid: Option<f64>, arrived: bool) -> Change {
    Change::Buy { item: key.into(), packs, paid, supplier: String::new(), date: DAY.into(), arrived }
}

fn finish(s: &mut Store, key: &str) -> State {
    let now = s.change(Change::Start { order: key.into() }).unwrap();
    let steps = now.orders.iter().find(|o| o.order.key == key).unwrap().order.steps.clone();
    for step in steps {
        s.change(Change::Step { order: key.into(), step, done: true }).unwrap();
    }
    s.change(Change::Finish { order: key.into() }).unwrap()
}

#[test]
fn quantities_match_the_design() {
    let s = store(&project()).state().unwrap();
    // On the boards, then on the trial pieces.
    for (key, boards, trials) in [
        ("SKPMAME010", 100.0, 14.0),
        ("CPG135301D02", 14.0, 1.0),
        ("LTW-C230DS", 171.0, 19.0),
        ("PEC11R-4220F-S0024", 6.0, 0.0),
        ("PEC11D-4120F-S0015", 3.0, 0.0),
        ("RP2040", 4.0, 0.0),
        ("PEC09-2315F-N0015", 1.0, 1.0),
        ("USB4105-GF-A", 5.0, 0.0),
        ("display-kit", 2.0, 0.0),
        ("outside-screen", 3.0, 0.0),
    ] {
        assert_eq!(item(&s, key).needed, boards + trials, "{key}");
    }
    assert_eq!(item(&s, "pcb-usb").packs_to_buy, 1.0);
    // One roll does for every panel.
    assert_eq!(item(&s, "tape-05").needed, 1.0);
    assert_eq!(item(&s, "T-nut, guided, I-type slot 8, M8 (S8ISMONM8)").needed, 380.0);
}

#[test]
fn the_chosen_parts_cost_what_the_specification_says() {
    let s = store(&project()).state().unwrap();
    let chosen = ["gpu", "cpu", "cooler", "motherboard", "memory", "ssd", "psu", "case", "windows", "outside-screen", "screen-arm", "yoke", "throttles", "pedals", "seat"];
    let sum: f64 = chosen.iter().map(|k| item(&s, k)).map(|i| i.item.price.unwrap() * i.packs_to_buy).sum();
    assert!((sum - 4167.01).abs() < 0.005, "{sum}");
    let metal: f64 = s.items.iter().filter(|i| i.item.category == "Aluminium").map(|i| i.item.price.unwrap() * i.packs_to_buy).sum();
    assert!((metal - 726.0).abs() < 2.0, "{metal}");
    assert!(s.money.unpriced > 0, "parts without a price must be counted, not left out");
    assert_eq!(
        item(&s, "station").cost.unpriced,
        s.items
            .iter()
            .filter(|i| !i.item.made
                && i.item.price.is_none()
                && !["330 Ω resistor, coupons", "M3 × 20 mm screw and nut", "M3 × 16 mm screw and nut"].contains(&i.item.key.as_str()))
            .count()
    );
}

#[test]
fn buying_everything_and_doing_every_order_finishes_the_station() {
    let mut s = store(&designed());
    let mut now = s.state().unwrap();
    let mut rounds = 0;
    while now.orders.iter().any(|o| o.status != Status::Done) {
        rounds += 1;
        assert!(rounds < 60, "stuck: {:?}", now.orders.iter().filter(|o| o.status != Status::Done).map(|o| (&o.order.key, &o.waits)).collect::<Vec<_>>());
        let to_buy: Vec<_> = now.items.iter().filter(|i| i.packs_to_buy > 0.0 && i.released).map(|i| (i.item.key.clone(), i.packs_to_buy, i.item.price)).collect();
        for (key, packs, price) in to_buy {
            s.change(buy(&key, packs, price.map(|p| p * packs), true)).unwrap();
        }
        now = s.state().unwrap();
        let ready: Vec<_> = now.orders.iter().filter(|o| o.status == Status::Ready).map(|o| o.order.key.clone()).collect();
        for key in ready {
            now = finish(&mut s, &key);
        }
    }
    assert_eq!(item(&now, "station").free, 1.0);
    assert_eq!((now.money.to_spend, now.money.unpriced), (0.0, 0));
    for i in now.items.iter().filter(|i| i.item.made && !i.item.trial && i.item.key != "station") {
        assert_eq!(i.free, 0.0, "{} is left over", i.item.key);
    }
    assert!(now.items.iter().all(|i| i.free > -1e-6));
}

#[test]
fn an_order_takes_its_parts_and_gives_them_back() {
    let mut s = store(&project());
    let parts: Vec<_> = project().orders.iter().find(|o| o.key == "board-joystick").unwrap().parts.clone().into_iter().collect();
    assert!(s.change(Change::Start { order: "board-joystick".into() }).is_err());
    for (key, _) in &parts {
        let now = s.change(buy(key, 1.0, Some(1.0), false)).unwrap();
        assert_ne!(status(&now, "board-joystick"), Status::Ready, "ordered isn't arrived");
    }
    let ids: Vec<_> = s.state().unwrap().purchases.iter().map(|p| p.id).collect();
    for id in &ids {
        s.change(Change::Arrive { id: *id, date: DAY.into() }).unwrap();
    }
    assert!(s.change(Change::Arrive { id: ids[0], date: DAY.into() }).is_err());
    let now = s.change(Change::Start { order: "board-joystick".into() }).unwrap();
    assert_eq!(item(&now, "RKJXM1015004").free, 0.0);
    assert!(s.change(Change::Unbuy { id: ids[0] }).unwrap_err().contains("already used"));
    assert_eq!(s.state().unwrap().purchases.len(), ids.len(), "a refused change leaves nothing behind");
    assert_eq!(s.change(Change::Finish { order: "board-joystick".into() }).unwrap_err(), "Tick every step first.");
    let now = s.change(Change::Reopen { order: "board-joystick".into() }).unwrap();
    assert_eq!(item(&now, "RKJXM1015004").free, 1.0);
    s.change(Change::Unbuy { id: ids[0] }).unwrap();
}

#[test]
fn a_later_order_keeps_an_earlier_one_from_being_undone() {
    let mut s = store(&project());
    for key in ["design-arms", "ask-screens"] {
        finish(&mut s, key);
    }
    s.change(Change::Start { order: "design-covers".into() }).unwrap();
    assert!(s.change(Change::Reopen { order: "design-arms".into() }).unwrap_err().contains("WO-006"));
    s.change(Change::Reopen { order: "ask-screens".into() }).unwrap();
}

#[test]
fn a_new_plan_keeps_what_the_user_did() {
    let mut plan = project();
    let mut s = store(&plan);
    assert!(!s.load(&plan).unwrap(), "the same plan again changes nothing");
    s.change(buy("gpu", 1.0, Some(900.0), true)).unwrap();
    s.change(Change::Price { item: "mouse".into(), price: Some(25.0), supplier: "Shop".into(), url: "https://example.com/".into() }).unwrap();
    s.change(Change::Note { order: "frame".into(), text: "Ask about delivery".into() }).unwrap();
    s.change(Change::Start { order: "ask-cdu".into() }).unwrap();
    let before = s.state().unwrap();
    let number = |s: &State, k: &str| s.orders.iter().find(|o| o.order.key == k).unwrap().number;

    plan.items.retain(|i| i.key != "gpu");
    plan.lines.retain(|l| l.child != "gpu");
    for o in &mut plan.orders {
        o.parts.shift_remove("gpu");
    }
    plan.orders.retain(|o| o.key != "ask-screens");
    plan.orders.iter_mut().find(|o| o.key == "ask-cdu").unwrap().steps.push("A new step".into());
    plan.items.iter_mut().filter(|i| i.gate.as_deref() == Some("ask-screens")).for_each(|i| i.gate = None);
    assert!(s.load(&plan).unwrap());
    let after = s.state().unwrap();
    assert!(item(&after, "gpu").dropped);
    assert_eq!(after.money.spent, 900.0);
    assert_eq!(item(&after, "mouse").item.price, Some(25.0));
    let find = |k: &str| after.orders.iter().find(|o| o.order.key == k).unwrap();
    assert_eq!(find("frame").my_note, "Ask about delivery");
    assert_eq!(find("ask-cdu").status, Status::Started);
    assert_eq!(find("ask-cdu").order.steps.len(), 3, "a started order keeps its steps");
    assert_eq!(number(&before, "frame"), number(&after, "frame"), "numbers never change");
    assert!(!after.orders.iter().any(|o| o.order.key == "ask-screens"));
}

#[test]
fn bad_input_is_refused() {
    let mut s = store(&project());
    for bad in [buy("gpu", 0.0, None, true), buy("gpu", f64::NAN, None, true), buy("gpu", 1.0, Some(-1.0), true), buy("fgp", 1.0, None, true), buy("nothing", 1.0, None, true)] {
        assert!(s.change(bad).is_err());
    }
    let dated = |date: &str| Change::Buy { item: "gpu".into(), packs: 1.0, paid: None, supplier: String::new(), date: date.into(), arrived: true };
    assert!(s.change(dated("2027-02-30")).is_err());
    assert!(s.change(dated("now")).is_err());
    assert!(s.change(Change::Price { item: "gpu".into(), price: None, supplier: String::new(), url: "javascript:alert(1)".into() }).is_err());
    assert!(s.change(Change::Step { order: "ask-cdu".into(), step: "Ask".into(), done: true }).is_err());
    assert!(s.state().unwrap().purchases.is_empty());
}

#[test]
fn it_says_what_an_order_waits_for() {
    let s = store(&project()).state().unwrap();
    let waits = |k: &str| &s.orders.iter().find(|o| o.order.key == k).unwrap().waits;
    assert!(waits("lit-button").iter().any(|w| matches!(w, Wait::Hold { .. })));
    assert!(waits("release-dcp").contains(&Wait::Order { order: "button-coupon".into() }));
    assert!(waits("board-usb").contains(&Wait::Part { item: "pcb-usb".into(), short: 5.0, coming: 0.0 }));
    assert_eq!(status(&s, "ask-screens"), Status::Ready);
}

#[test]
fn it_survives_a_restart() {
    let file = std::env::temp_dir().join(format!("jobview-test-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    {
        let mut s = Store::open(&file).unwrap();
        s.load(&project()).unwrap();
        s.change(buy("cpu", 1.0, Some(338.99), false)).unwrap();
    }
    let moved = file.with_extension("moved.db");
    let _ = std::fs::remove_file(&moved);
    copy(&file, &moved).unwrap();
    assert!(copy(&file, &moved).is_err(), "a copy never replaces a database");
    for f in [&file, &moved] {
        let s = Store::open(f).unwrap().state().unwrap();
        assert_eq!(s.purchases.len(), 1);
        std::fs::remove_file(f).unwrap();
    }
}

#[test]
fn spreadsheets_have_every_row() {
    let s = store(&project()).state().unwrap();
    let read = |what: &str| csv::Reader::from_reader(export(&s, what).unwrap().as_bytes()).records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(read("buying").len(), s.items.iter().filter(|i| !i.item.made).count());
    assert_eq!(read("orders").len(), s.orders.len());
    let bom = read("bom");
    assert_eq!(&bom[0][1], "CJ4 station, complete");
    let leds: f64 = bom.iter().filter(|r| &r[2] == "LTW-C230DS").map(|r| r[4].parse::<f64>().unwrap()).sum();
    assert_eq!(leds, 190.0);
    assert!(export(&s, "secrets").is_err());
}

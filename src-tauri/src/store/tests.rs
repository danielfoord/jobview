use super::*;
use crate::project::{
    Bought, DesignFile, Edit, Kind, Order, OrderView, POUNDS, Part, PartView, Progress, Purchase, Search, Source, Status, Step, Wait, find_order, find_part, is_key,
};
use crate::spreadsheets::export;
use serde_json::{Value, json};
use std::collections::HashSet;

/// A project in a folder of its own, gone again at the end. `.0` is as the MCP server has it.
pub(crate) struct Kept(pub Res<Store>, PathBuf);

impl std::ops::Deref for Kept {
    type Target = Store;
    fn deref(&self) -> &Store {
        self.0.as_ref().unwrap()
    }
}

impl std::ops::DerefMut for Kept {
    fn deref_mut(&mut self) -> &mut Store {
        self.0.as_mut().unwrap()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

pub(crate) fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jobview-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn keep(project: &Project) -> Kept {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = folder(&format!("kept-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    Kept(Store::create(&dir.join("project"), &dir.join("data"), project), dir)
}

/// A made-up project with something of everything, beside a design whose files are empty.
pub(crate) fn observatory() -> Kept {
    let s = store(&made_up());
    let design = s.path().parent().unwrap();
    std::fs::create_dir(design.join(".git")).unwrap();
    lay_out(design);
    s
}

pub(crate) fn made_up() -> Project {
    Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/observatory")).read().unwrap().0
}

/// The files that the made-up project names in its design.
pub(crate) fn lay_out(design: &Path) {
    let p = made_up();
    let boards = ["sensor", "usb", "main"].map(|b| format!("boards/{b}.kicad_pcb"));
    let files = p.parts.iter().flat_map(|p| &p.design_files).map(|f| &f.file).chain(p.orders.iter().map(|o| &o.file));
    for file in files.chain(&boards).filter(|f| !f.is_empty()) {
        let file = design.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    std::fs::write(design.join("panel/panel.step"), "#1=PRODUCT('face','face','',());#2=PRODUCT('knob','knob','',());").unwrap();
}

pub(crate) fn store(project: &Project) -> Kept {
    keep(project)
}

/// Two boxes with a lid and four screws each go into a crate.
pub(crate) fn plan() -> Project {
    let part = |key: &str, name: &str| Part { key: key.into(), name: name.into(), pack: 1.0, category: "Things".into(), ..Default::default() };
    let bought = |key: &str, name: &str| Part { sources: vec![Source { price: Some(0.1), currency: POUNDS.into(), ..Default::default() }], ..part(key, name) };
    let made = |key: &str, name: &str| Part { made: true, ..part(key, name) };
    let order = |number: i64, key: &str, quantity: f64, parts: &[(&str, f64)]| Order {
        key: project::order_key(number),
        makes: Some(key.into()),
        quantity,
        name: format!("Make {key}"),
        stage: "Work".into(),
        parts: parts.iter().map(|(k, q)| (k.to_string(), *q)).collect(),
        steps: vec![Step { text: "Do it".into(), done: false }],
        ..Default::default()
    };
    Project {
        about: project::About { name: "Crate".into(), root: "crate".into(), stages: vec!["Work".into()], last_order: 2, ..Default::default() },
        parts: vec![bought("screw", "Screw"), bought("lid", "Lid"), bought("glue", "Glue"), made("box", "Box"), made("crate", "Crate")],
        orders: vec![order(1, "box", 2.0, &[("screw", 8.2), ("lid", 2.0), ("glue", 0.2)]), order(2, "crate", 1.0, &[("box", 2.0)])],
        ..Default::default()
    }
}

/// As the page and the MCP server send them.
fn edits(what: Value) -> Change {
    serde_json::from_value(json!({ "do": "edit", "edits": what })).unwrap()
}

pub(crate) fn done(s: &mut Kept, what: Value) -> Done {
    s.make(edits(what), false).unwrap()
}

fn refused(s: &mut Kept, what: Value) -> String {
    s.make(edits(what), false).unwrap_err()
}

fn part<'a>(s: &'a State, name: &str) -> &'a PartView {
    find_part(s, name, "part", |_| true).unwrap()
}

fn order<'a>(s: &'a State, name: &str) -> &'a OrderView {
    find_order(s, name).unwrap()
}

fn line(s: &State, parent: &str, child: &str) -> Option<f64> {
    let key = |n: &str| &part(s, n).part.key;
    s.lines.iter().find(|l| l.parent == *key(parent) && l.child == *key(child)).map(|l| l.quantity)
}

fn buy(s: &mut Kept, part: &str, packs: f64) {
    let lines = vec![Bought { part: part.into(), packs, paid: Some(2.0), shop: String::new() }];
    s.change(Change::Buy { lines, date: "2027-01-05".into(), arrived: true }).unwrap();
}

#[test]
fn a_part_is_added_to_an_order_and_changed() {
    let mut s = store(&plan());
    let new = json!([{ "do": "add_part", "name": "Hinge", "category": "things", "pack": 2, "price": 3.0, "shop": "Shop", "orders": [{ "order": "WO-001", "quantity": 4 }] }]);
    let d = done(&mut s, new.clone());
    assert_eq!(d.says, ["New part Hinge: WO-001 takes 4"]);
    let i = part(&d.state, "Hinge");
    assert_eq!((i.part.key.as_str(), i.part.category.as_str(), i.needed, i.packs_to_buy, i.price), ("hinge", "Things", 4.0, 2.0, Some(3.0)));
    assert_eq!(line(&d.state, "Box", "Hinge"), Some(2.0), "what goes into one box agrees with the order for two");
    assert!(refused(&mut s, new).contains("already a part called Hinge"));

    let d = done(&mut s, json!([{ "do": "change_part", "part": "hinge", "name": "Hinge, 20 mm", "mpn": "H20", "pack": 10 }]));
    let i = part(&d.state, "hinge");
    assert_eq!((i.part.name.as_str(), i.part.mpn.as_str(), i.packs_to_buy), ("Hinge, 20 mm", "H20", 1.0));
    assert_eq!((i.price, i.shop.as_str()), (None, "Shop"), "the price was for another pack");
    let d = done(
        &mut s,
        json!([{ "do": "add_order", "name": "Ask", "stage": "Work", "steps": ["Ask."] }, { "do": "change_part", "part": "hinge", "do_not_order_before": "WO-003 Ask" }]),
    );
    assert_eq!(d.state.problems.len(), 0);
    assert!(!part(&d.state, "hinge").released);
}

#[test]
fn a_part_that_only_its_own_order_would_release_is_refused() {
    let mut s = store(&plan());
    // The box needs the lid, and the lid would wait for the crate, which needs the box.
    let e = refused(&mut s, json!([{ "do": "change_part", "part": "Lid", "do_not_order_before": "WO-002" }]));
    assert!(e.contains("wait for each other") && e.contains("WO-001") && e.contains("WO-002"), "{e}");
}

#[test]
fn a_retired_part_leaves_the_list_but_its_purchases_stay() {
    let mut s = store(&plan());
    buy(&mut s, "lid", 1.0);
    let before = s.state().unwrap();
    assert!(before.money.to_spend > 0.9 && part(&before, "Lid").packs_to_buy == 1.0);
    let d = done(&mut s, json!([{ "do": "retire_part", "part": "Lid" }]));
    let i = part(&d.state, "Lid");
    assert!(i.part.retired && i.packs_to_buy == 0.0 && i.needed == 0.0 && i.bought == 1.0);
    assert!((before.money.to_spend - d.state.money.to_spend - 0.1).abs() < 1e-9);
    assert_eq!((d.state.money.spent, d.state.purchases.len()), (2.0, 1));
    assert_eq!(line(&d.state, "Box", "Lid"), None);
    assert!(d.says[0].contains("not needed any more in WO-001") && d.says[0].contains("stays recorded: 1"), "{:?}", d.says);
    assert!(d.doubts.is_empty(), "{:?}", d.doubts);
    assert!(refused(&mut s, json!([{ "do": "set_order_parts", "order": "WO-001", "parts": [{ "part": "Lid", "quantity": 1 }] }])).contains("retired"));
    let d = done(&mut s, json!([{ "do": "bring_back_part", "part": "Lid" }]));
    assert!(!part(&d.state, "Lid").part.retired);
    assert_eq!(d.doubts, ["No works order takes Lid, so it isn't on the buying list."]);
}

#[test]
fn a_part_takes_the_place_of_another() {
    let mut s = store(&plan());
    let d = done(&mut s, json!([{ "do": "add_part", "name": "Clip", "category": "Things" }, { "do": "retire_part", "part": "Lid", "replaced_by": "Clip", "each": 3 }]));
    let o = &order(&d.state, "WO-001").order;
    assert_eq!((o.parts.get("clip"), o.parts.get("lid")), (Some(&6.0), None));
    assert_eq!((line(&d.state, "Box", "Clip"), part(&d.state, "Lid").part.replaced_by.as_deref()), (Some(3.0), Some("clip")));
    // Together with what the order takes of it already.
    let d = done(&mut s, json!([{ "do": "retire_part", "part": "Clip", "replaced_by": "Screw" }]));
    assert!((order(&d.state, "WO-001").order.parts["screw"] - 14.2).abs() < 1e-9);
    for (what, why) in [
        (json!({ "do": "retire_part", "part": "Glue", "replaced_by": "Glue" }), "replace itself"),
        (json!({ "do": "retire_part", "part": "Glue", "replaced_by": "Lid" }), "retired"),
        (json!({ "do": "retire_part", "part": "Clip" }), "already"),
        (json!({ "do": "retire_part", "part": "Crate" }), "whole list"),
    ] {
        let e = refused(&mut s, json!([what]));
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn an_order_that_has_begun_keeps_its_parts() {
    let mut s = store(&plan());
    for (part, packs) in [("screw", 9.0), ("lid", 2.0), ("glue", 1.0)] {
        buy(&mut s, part, packs);
    }
    s.change(Change::Start { order: "WO-001".into() }).unwrap();
    let e = refused(&mut s, json!([{ "do": "set_order_parts", "order": "WO-001", "parts": [{ "part": "Lid", "quantity": 1 }] }]));
    assert!(e.contains("has been started"), "{e}");
    for change in [json!({ "after": [] }), json!({ "hold": "Wait" }), json!({ "quantity": 3 })] {
        let mut what = json!({ "do": "change_order", "order": "WO-001" });
        what.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        assert!(refused(&mut s, json!([what])).contains("has been started"));
    }
    assert!(refused(&mut s, json!([{ "do": "remove_order", "order": "WO-001" }])).contains("has been started"));
    let d = done(&mut s, json!([{ "do": "retire_part", "part": "Lid" }]));
    assert_eq!((order(&d.state, "WO-001").order.parts.get("lid"), line(&d.state, "Box", "Lid")), (Some(&2.0), Some(1.0)));
    assert!(d.says[0].contains("WO-001 took it already"));
    assert_eq!(part(&d.state, "Lid").packs_to_buy, 0.0);
    // Then it says so, as the order would take it again.
    let now = s.change(Change::Reopen { order: "WO-001".into() }).unwrap();
    assert!(now.problems.iter().any(|p| p.text == "WO-001 Make box takes Lid, which is retired."), "{:?}", now.problems);
}

#[test]
fn what_an_order_takes_is_changed() {
    let mut s = store(&plan());
    let d = done(
        &mut s,
        json!([{ "do": "set_order_parts", "order": "WO-001", "parts": [{ "part": "Screw", "quantity": 10 }, { "part": "Lid", "quantity": 0 }, { "part": "Glue", "quantity": 1, "used_up": false }] }]),
    );
    let o = &order(&d.state, "WO-001").order;
    assert_eq!((o.parts.get("screw"), o.parts.get("lid"), o.parts.get("glue"), o.needs.get("glue")), (Some(&10.0), None, None, Some(&1.0)));
    assert_eq!((line(&d.state, "Box", "Screw"), line(&d.state, "Box", "Lid"), line(&d.state, "Box", "Glue")), (Some(5.0), None, None));
    assert_eq!(d.says, ["WO-001 Make box: 10 × Screw, was 8.2; no Lid; 1 × Glue, was 0.2"]);
    assert_eq!(d.doubts, ["No works order takes Lid, so it isn't on the buying list."]);
    for (parts, why) in [
        (json!([{ "part": "Lid", "quantity": 0 }]), "doesn't use Lid"),
        (json!([{ "part": "Screw", "quantity": -1 }]), "isn't a quantity"),
        (json!([{ "part": "Box", "quantity": 1 }]), "part of itself"),
        (json!([{ "part": "Crate", "quantity": 1 }]), "wait for each other"),
        (json!([{ "part": "Scre", "quantity": 1 }]), "Which one: Screw?"),
        (json!([]), "Which parts?"),
    ] {
        let e = refused(&mut s, json!([{ "do": "set_order_parts", "order": "WO-001", "parts": parts }]));
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn an_order_is_added_changed_and_removed() {
    let mut s = store(&plan());
    let d = done(
        &mut s,
        json!([{ "do": "add_order", "name": "Paint it", "stage": "work", "after": ["WO-002"], "steps": ["Sand it.", "Paint it."], "parts": [{ "part": "Glue", "quantity": 1 }] }]),
    );
    let o = order(&d.state, "WO-003");
    assert_eq!((o.order.stage.as_str(), &o.order.after[..], o.order.parts["glue"], o.status), ("Work", &["WO-002".to_string()][..], 1.0, Status::Waiting));
    let d = done(
        &mut s,
        json!([{ "do": "change_order", "order": "Paint it", "name": "Paint the crate", "hold": "No colour yet", "file": "paint.md", "after": [], "steps": ["Sand it.", "Paint it twice."] }]),
    );
    let o = &order(&d.state, "WO-003").order;
    assert_eq!((o.name.as_str(), o.hold.as_str(), o.file.as_str(), o.after.len(), o.steps.len()), ("Paint the crate", "No colour yet", "paint.md", 0, 2));
    for (what, why) in [
        (json!({ "do": "change_order", "order": "WO-003", "after": ["WO-003"] }), "WO-003 Paint the crate ▸ WO-003 Paint the crate"),
        (json!({ "do": "change_order", "order": "WO-001", "after": ["WO-002"] }), "wait for each other"),
        (json!({ "do": "change_order", "order": "WO-003", "stage": "Wrok" }), "There are: Work."),
        (json!({ "do": "change_order", "order": "WO-003", "steps": ["A", "A"] }), "twice"),
        (json!({ "do": "change_order", "order": "WO-003", "steps": [] }), "at least one step"),
        (json!({ "do": "change_order", "order": "WO-003", "quantity": 2 }), "makes nothing"),
        (json!({ "do": "change_order", "order": "WO-003" }), "Nothing would change"),
        (json!({ "do": "change_order", "order": "WO-030", "hold": "" }), "no works order WO-030"),
        (json!({ "do": "remove_order", "order": "WO-001" }), "Retire that part instead"),
    ] {
        let e = refused(&mut s, json!([what]));
        assert!(e.contains(why), "{e}");
    }
    done(&mut s, json!([{ "do": "change_order", "order": "WO-002", "after": ["WO-003"] }]));
    assert!(refused(&mut s, json!([{ "do": "remove_order", "order": "WO-003" }])).contains("WO-002 Make crate waits for WO-003"));
    let d = done(&mut s, json!([{ "do": "change_order", "order": "WO-002", "after": [] }, { "do": "remove_order", "order": "WO-003" }]));
    assert_eq!(d.state.orders.len(), 2);
    let d = done(&mut s, json!([{ "do": "add_order", "name": "Paint it", "stage": "Work", "steps": ["Paint it."] }]));
    assert_eq!(d.state.orders.last().unwrap().number, 4, "a number is never used again");
}

#[test]
fn a_step_that_stays_keeps_its_tick() {
    let mut s = store(&plan());
    done(&mut s, json!([{ "do": "add_order", "name": "Look", "stage": "Work", "steps": ["One", "Two"] }]));
    s.change(Change::Start { order: "WO-003".into() }).unwrap();
    for step in ["One", "Two"] {
        s.change(Change::Step { order: "WO-003".into(), step: step.into(), done: true }).unwrap();
    }
    let d = done(&mut s, json!([{ "do": "change_order", "order": "Look", "steps": ["Zero", "Two", "One, well"] }]));
    assert_eq!(order(&d.state, "Look").order.steps.iter().map(|s| s.done).collect::<Vec<_>>(), [false, true, false]);
    assert!(d.says[0].contains("that tick is gone"), "{:?}", d.says);
}

#[test]
fn an_order_makes_something_new_and_its_quantity_moves_its_parts() {
    let mut s = store(&plan());
    let d = done(
        &mut s,
        json!([
            { "do": "add_part", "name": "Handle", "made": true, "category": "Work" },
            { "do": "add_order", "name": "Print handles", "stage": "Work", "makes": "Handle", "quantity": 2, "steps": ["Print them."], "parts": [{ "part": "Glue", "quantity": 1 }] },
            { "do": "set_order_parts", "order": "WO-002", "parts": [{ "part": "Handle", "quantity": 4 }] },
        ]),
    );
    assert_eq!(d.doubts, ["WO-002 Make crate can never start: it needs 4 of Handle, but the works orders leave 2."]);
    let d = done(&mut s, json!([{ "do": "change_order", "order": "Print handles", "quantity": 4 }]));
    assert_eq!((order(&d.state, "Print handles").order.parts["glue"], line(&d.state, "Handle", "Glue"), d.state.problems.len()), (2.0, Some(0.5), 0));
    // What makes it goes with it.
    let d = done(&mut s, json!([{ "do": "retire_part", "part": "Handle" }]));
    assert!(!d.state.orders.iter().any(|o| o.order.name == "Print handles") && line(&d.state, "Crate", "Handle").is_none() && line(&d.state, "Handle", "Glue").is_none());
    assert!((part(&d.state, "Glue").needed - 0.2).abs() < 1e-9 && d.state.problems.is_empty() && d.doubts.is_empty());
}

#[test]
fn comments_are_set_added_to_and_removed() {
    let mut s = store(&plan());
    for (what, title) in [(json!({ "order": "WO-001" }), "WO-001 Make box"), (json!({ "part": "Lid" }), "Lid")] {
        let set = |more: Value| {
            let mut one = what.clone();
            one["do"] = json!("set_comments");
            one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!([one])
        };
        let now = |s: &Kept| {
            let s = s.state().unwrap();
            if title == "Lid" { part(&s, "Lid").part.comments.clone() } else { order(&s, "WO-001").order.comments.clone() }
        };
        assert_eq!(done(&mut s, set(json!({ "text": "Don't buy\r\nthe lids \n" }))).says, [format!("Comments on {title} changed")]);
        assert_eq!(now(&s), "Don't buy\nthe lids");
        done(&mut s, set(json!({ "text": "- 4 mm", "add": true })));
        assert_eq!(now(&s), "Don't buy\nthe lids\n\n- 4 mm");
        assert!(refused(&mut s, set(json!({ "text": "Mine", "was": "Don't buy\nthe lids" }))).contains("changed meanwhile"), "somebody added to it");
        let text = now(&s);
        assert!(refused(&mut s, set(json!({ "text": text }))).contains("say that already"));
        assert_eq!(done(&mut s, set(json!({ "text": "", "was": text }))).says, [format!("Comments on {title} removed")]);
        assert_eq!(now(&s), "");
    }
    assert!(refused(&mut s, json!([{ "do": "set_comments", "text": "Of what?" }])).contains("name one of them"));
}

#[test]
fn a_preview_changes_nothing_and_one_bad_change_stops_all() {
    let mut s = store(&plan());
    let before = files(&s);
    let good = json!({ "do": "retire_part", "part": "Lid" });
    let d = s.make(edits(json!([good, { "do": "add_part", "name": "Clip", "category": "Things" }])), true).unwrap();
    assert_eq!((d.says.len(), part(&d.state, "Lid").part.retired), (2, true));
    assert_eq!(files(&s), before);
    let e = refused(&mut s, json!([good, { "do": "retire_part", "part": "Lidd" }]));
    assert_eq!(e, "Change 2 of 2: There is no part Lidd.");
    assert!(refused(&mut s, json!([])).contains("What is to change?"));
    assert_eq!(files(&s), before);
}

#[test]
fn misspelt_fields_are_refused() {
    for bad in [
        json!({ "do": "retire_part", "part": "Lid", "replacedby": "Glue" }),
        json!({ "do": "change_part", "part": "Lid", "quantitty": 2 }),
        json!({ "do": "start", "order": "WO-001" }),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).unwrap_err().to_string().contains("unknown"));
    }
}

#[test]
fn model_files_are_added_replaced_and_removed() {
    let dir = folder("edit-models");
    let file = |name: &str| {
        std::fs::write(dir.join(name), name).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    };

    let mut p = plan();
    p.parts[0].design_files = vec![DesignFile { file: "screw.step".into(), parts: vec![] }];
    let mut s = store(&p);
    let copies = s.path().join("models");
    let kept = || std::fs::read_dir(copies.join("lid")).map_or(0, |d| d.count());
    let (a, b) = (file("a.stl"), file("b.stl"));
    s.make(edits(json!([{ "do": "add_model", "part": "Lid", "path": a }])), true).unwrap();
    assert_eq!(kept(), 0, "a preview keeps no file");
    refused(&mut s, json!([{ "do": "add_model", "part": "Lid", "path": a }, { "do": "add_model", "part": "Lid", "path": dir.join("c.stl") }]));
    refused(&mut s, json!([{ "do": "add_model", "part": "Lid", "path": "a.stl" }]));
    assert_eq!(kept(), 0, "nor does what is refused");
    let d = done(&mut s, json!([{ "do": "add_model", "part": "Lid", "path": a }]));
    let first = part(&d.state, "Lid").models[0].clone();
    assert_eq!(std::fs::read_to_string(first.path.as_ref().unwrap()).unwrap(), "a.stl");
    let d = done(&mut s, json!([{ "do": "replace_model", "part": "Lid", "model": first.id, "path": b }]));
    let models = &part(&d.state, "Lid").models;
    assert_eq!((models.len(), models[0].name.as_str(), kept()), (1, "b.stl", 1));
    let d = done(&mut s, json!([{ "do": "remove_model", "part": "Lid" }]));
    assert_eq!((part(&d.state, "Lid").models.len(), copies.join("lid").exists()), (0, false));
    // The same name again: only in place of the other.
    done(&mut s, json!([{ "do": "add_model", "part": "Lid", "path": a }]));
    assert!(refused(&mut s, json!([{ "do": "add_model", "part": "Lid", "path": a }])).contains("already"));
    file("a.stl");
    std::fs::write(&a, "newer").unwrap();
    done(&mut s, json!([{ "do": "replace_model", "part": "Lid", "path": a }]));
    assert_eq!((std::fs::read_to_string(copies.join("lid/a.stl")).unwrap().as_str(), kept()), ("newer", 1));
    // One of the design's is only taken off the list.
    let d = done(&mut s, json!([{ "do": "replace_model", "part": "Screw", "model": "screw.step", "path": a }]));
    assert_eq!(part(&d.state, "Screw").models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["a.stl"]);
    assert!(refused(&mut s, json!([{ "do": "remove_model", "part": "Screw", "model": "screw.step" }])).contains("no model file"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_of_the_design_is_linked_and_any_other_copied() {
    let mut s = observatory();
    let root = s.path().parent().unwrap().to_path_buf();
    let file = |name: &str, text: &str| {
        let file = root.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file.to_string_lossy().into_owned()
    };
    let shown = |s: &State, key: &str| {
        let i = s.parts.iter().find(|i| i.part.key == key).unwrap();
        i.models.iter().map(|m| (m.name.clone(), m.parts.join("+"), m.id.is_none())).collect::<Vec<_>>()
    };
    let link = |name: &str, parts: &str| (name.to_string(), parts.to_string(), true);
    let whole = file("rig/rig.step", "#1=PRODUCT('seat','seat','',());#2=PRODUCT('mouse mat','mouse mat','',());");

    // By its whole path, or from the design's folder.
    let d = done(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": whole, "names": ["mouse"] }]));
    assert!(d.says[0].ends_with("linked to rig/rig.step of the design, as mouse") && d.doubts.is_empty(), "{:?} {:?}", d.says, d.doubts);
    assert_eq!(shown(&d.state, "mouse"), [link("rig/rig.step", "mouse")]);
    assert!(!s.path().join("models/mouse").exists(), "no copy");
    assert!(refused(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": "rig/rig.step" }])).contains("already"));

    // A newer one shows without doing anything.
    let version = |s: &State| s.parts.iter().find(|i| i.part.key == "mouse").unwrap().models[0].version.clone();
    file("rig/rig.step", "#1=PRODUCT('mouse mat, wide','mouse mat, wide','',());");
    assert_ne!(version(&s.state().unwrap()), version(&d.state));

    // The same file again keeps its names, unless others are given. One that isn't in it is a doubt.
    let d = done(
        &mut s,
        json!([{ "do": "add_model", "part": "mouse", "path": "panel/panel.step" }, { "do": "replace_model", "part": "mouse", "model": "rig/rig.step", "path": "rig/../rig/rig.step" }]),
    );
    assert_eq!(shown(&d.state, "mouse"), [link("rig/rig.step", "mouse"), link("panel/panel.step", "")], "in its place");
    let d = done(&mut s, json!([{ "do": "replace_model", "part": "mouse", "model": "rig/rig.step", "path": "rig/rig.step", "names": ["cat"] }]));
    assert!(d.doubts.iter().any(|d| d.contains("“cat”")), "{:?}", d.doubts);

    // From elsewhere it is a copy, also with a link in the design that leads there. That has no names.
    let outside = folder("elsewhere");
    let theirs = outside.join("mouse.stl").to_string_lossy().into_owned();
    std::fs::write(&theirs, "theirs").unwrap();
    assert!(refused(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": theirs, "names": ["mouse"] }])).contains("Leave out the names"));
    for not in ["rig/none.step", "../elsewhere.step", "rig"] {
        assert!(refused(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": not }])).contains("The design has no file"), "{not}");
    }
    file("rig/notes.txt", "");
    assert!(refused(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": "rig/notes.txt" }])).contains("can be linked"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&theirs, root.join("rig/mouse.stl")).unwrap();
    let from = if cfg!(unix) { root.join("rig/mouse.stl").to_string_lossy().into_owned() } else { theirs };
    let d = done(&mut s, json!([{ "do": "add_model", "part": "mouse", "path": from }]));
    assert_eq!(shown(&d.state, "mouse")[0], ("mouse.stl".into(), String::new(), false));
    // Another part's copy is no file of the design.
    let copy = s.path().join("models/mouse/mouse.stl").to_string_lossy().into_owned();
    let d = done(&mut s, json!([{ "do": "add_model", "part": "camera", "path": copy }]));
    assert!(shown(&d.state, "camera").contains(&("mouse.stl".into(), String::new(), false)));

    // A link goes, and the file stays.
    let d = done(&mut s, json!([{ "do": "remove_model", "part": "mouse", "model": "rig/rig.step" }]));
    assert!(d.says[0].ends_with("no longer linked to rig/rig.step"), "{:?}", d.says);
    assert!(root.join("rig/rig.step").exists());
    std::fs::remove_dir_all(outside).unwrap();
}

#[test]
fn an_old_copy_of_a_file_of_the_design_is_pointed_out_until_it_is_a_link() {
    let mut s = observatory();
    let root = s.path().parent().unwrap().to_path_buf();
    let copy = s.path().join("models/mouse/rig.step");
    for file in [&copy, &root.join("rig/rig.step"), &root.join("node_modules/x/rig.step"), &root.join("other/.git/x"), &root.join("other/rig.step")] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "one").unwrap();
    }
    let told = |s: &Kept| s.state().unwrap().problems.into_iter().map(|p| p.text).filter(|t| t.contains("copy of")).collect::<Vec<_>>();
    assert!(told(&s).is_empty(), "it is the same");
    // As long, so only the contents tell.
    std::fs::write(root.join("rig/rig.step"), "two").unwrap();
    std::fs::File::options().write(true).open(root.join("rig/rig.step")).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    let all = told(&s);
    assert!(all.len() == 1 && all[0].ends_with("has a copy of rig.step, but the design's rig/rig.step is different."), "{all:?}");
    // Another of that name is what was copied.
    std::fs::create_dir_all(root.join("old")).unwrap();
    std::fs::write(root.join("old/rig.step"), "one").unwrap();
    assert!(told(&s).is_empty());
    std::fs::remove_dir_all(root.join("old")).unwrap();
    let d = done(&mut s, json!([{ "do": "replace_model", "part": "mouse", "path": "rig/rig.step" }]));
    assert!(d.says[0].ends_with("rig.step replaced: linked to rig/rig.step of the design"), "{:?}", d.says);
    assert!(told(&s).is_empty() && !copy.exists());
}

#[test]
fn a_window_that_is_open_sees_what_another_program_changed_on_every_screen() {
    let window = store(&plan());
    let mut other = Kept(Store::open(window.path(), &window.data), PathBuf::new());
    // The app looks at this every second, and loads the list again once it is another.
    let version = window.version();
    other.make(edits(json!([{ "do": "retire_part", "part": "Lid" }])), true).unwrap();
    assert_eq!(window.version(), version, "a preview is no change");
    let new = json!([{ "do": "add_part", "name": "Clip", "category": "Things" }, { "do": "retire_part", "part": "Lid", "replaced_by": "Clip" }]);
    done(&mut other, new);
    assert_ne!(window.version(), version);
    let now = window.state().unwrap();
    assert!(export(&now, "bom").unwrap().contains("Clip") && !export(&now, "bom").unwrap().contains("Lid"));
    assert!(export(&now, "buying").unwrap().contains("Clip") && export(&now, "orders").unwrap().contains("Clip"));
}

/// The project as somebody left it who doesn't know the rules.
fn problems(change: impl Fn(&mut Project)) -> (State, Vec<String>) {
    let mut p = plan();
    change(&mut p);
    let state = keep(&p).state().unwrap();
    for what in ["buying", "bom", "orders"] {
        export(&state, what).unwrap();
    }
    let texts = state.problems.iter().map(|p| p.text.clone()).collect();
    (state, texts)
}

#[test]
fn a_line_to_a_missing_part_is_named_and_the_rest_works() {
    assert!(store(&plan()).state().unwrap().problems.is_empty());
    let (state, texts) = problems(|p| p.parts.retain(|i| i.key != "lid"));
    assert_eq!(texts, ["Box contains `lid`, which isn't in the parts list.", "WO-001 Make box needs `lid`, which isn't in the parts list."]);
    assert_eq!((state.parts.len(), state.lines.len(), state.orders.len()), (4, 4, 2));
    assert_eq!(state.parts.iter().find(|i| i.part.key == "crate").unwrap().cost.unpriced, 1, "its cost isn't complete");
    assert!(state.orders[0].waits.contains(&Wait::Missing { key: "lid".into() }));
    assert!(export(&state, "bom").unwrap().contains("lid (not in the parts list)"));
    let (_, texts) = problems(|p| p.parts.retain(|i| i.key != "crate"));
    assert!(texts.iter().any(|t| t.starts_with("The whole build")) && texts.iter().any(|t| t == "WO-002 Make crate makes `crate`, which isn't in the parts list."), "{texts:?}");
    let (_, texts) = problems(|p| p.orders[0].stage = "Play".into());
    assert_eq!(texts, ["WO-001 Make box is in the stage “Play”, which isn't one of the project's."]);
}

#[test]
fn a_circle_is_named_and_has_an_end() {
    let (state, texts) = problems(|p| _ = p.orders[0].parts.insert("crate".into(), 2.0));
    assert!(texts.iter().any(|t| t.contains("is part of itself: Box ▸ Crate ▸ Box")), "{texts:?}");
    assert_eq!(state.lines.len(), 4);
    let (_, texts) = problems(|p| p.orders[0].after = vec!["WO-002".into()]);
    assert_eq!(texts, ["These works orders wait for each other, so none can start: WO-002 Make crate ▸ WO-001 Make box ▸ WO-002 Make crate."]);
    let (_, texts) = problems(|p| p.orders[0].after = vec!["WO-009".into()]);
    assert_eq!(texts, ["WO-001 Make box waits for the works order `WO-009`, which isn't there."]);
    let (_, texts) = problems(|p| p.orders[0].quantity = 1.0);
    assert_eq!(texts, ["WO-002 Make crate can never start: it needs 2 of Box, but the works orders leave 1."]);
}

#[test]
fn a_file_of_the_design_is_looked_for_in_the_repository() {
    let mut p = plan();
    p.parts[1].design_files = ["parts/lid.stl", "gone.stl"].map(|f| DesignFile { file: f.into(), parts: vec![] }).into();
    let s = keep(&p);
    let texts = |s: &Store| s.state().unwrap().problems.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
    let gone = "The file gone.stl of Lid isn't there.";
    // In no repository: in the project's own folder.
    std::fs::create_dir_all(s.path().join("parts")).unwrap();
    std::fs::write(s.path().join("parts/lid.stl"), "").unwrap();
    assert_eq!(texts(&s), [gone]);
    assert_eq!(s.state().unwrap().problems[0].part.as_deref(), Some("lid"));
    // In one: beside the project. In a worktree `.git` is a file.
    let root = s.path().parent().unwrap().to_path_buf();
    std::fs::write(root.join(".git"), "gitdir: elsewhere").unwrap();
    assert_eq!(texts(&s), ["The file parts/lid.stl of Lid isn't there.", gone]);
    std::fs::create_dir_all(root.join("parts")).unwrap();
    std::fs::write(root.join("parts/lid.stl"), "").unwrap();
    assert_eq!(texts(&s), [gone]);
    assert_eq!(s.model(&ModelOf::Part { part: "lid".into(), n: 0 }).unwrap().path.unwrap(), root.join("parts/lid.stl").to_string_lossy());
    #[cfg(unix)]
    {
        let outside = folder("outside");
        std::fs::write(outside.join("x.stl"), "").unwrap();
        std::os::unix::fs::symlink(outside.join("x.stl"), root.join("gone.stl")).unwrap();
        assert_eq!(texts(&s), [gone], "a link out of the repository isn't followed");
        std::fs::remove_dir_all(outside).unwrap();
    }
    std::fs::create_dir_all(s.path().join("models/cap")).unwrap();
    std::fs::write(s.path().join("models/cap/cap.stl"), "").unwrap();
    assert!(texts(&s).iter().any(|p| p.contains("models/cap is for a part")));

    let s = observatory();
    assert_eq!(texts(&s), Vec::<String>::new());
    std::fs::remove_dir_all(s.path().parent().unwrap().join(".git")).unwrap();
    assert_eq!(texts(&s), ["13 files of the design aren't there, from desk/screen.step to desk/cut-list.csv."], "said once, when the design isn't there at all");
}

#[test]
fn a_board_is_found_from_its_step_file_inside_the_repository() {
    let mut p = plan();
    let top = format!("jobview-top-{}", std::process::id());
    let files = ["pcb/fab/lamp-1.2 ü.step", "pcb/lamp-1.2 ü.STP", "pcb/fab/old/lamp-1.2 ü.step", "pcb/lamp-1.2 ü.stl", "pcb/lamp-1.2 ü.kicad_pcb", &format!("{top}.step")];
    p.parts[1].design_files = files.map(|f| DesignFile { file: f.into(), parts: vec![] }).into();
    p.orders[0].file = "pcb/lamp.kicad_sch".into();
    p.orders[1].file = "pcb/fab/lamp-1.2 ü.step".into();
    let s = keep(&p);
    let root = s.path().parent().unwrap().to_path_buf();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("pcb/fab/old")).unwrap();
    for file in p.parts[1].design_files.iter().map(|f| f.file.as_str()).chain(["pcb/lamp.kicad_sch"]) {
        std::fs::write(root.join(file), "").unwrap();
    }
    // Beside the repository, so one folder above the last of them.
    let outside = root.with_file_name(format!("{}-outside", root.file_name().unwrap().to_string_lossy()));
    std::fs::create_dir(&outside).unwrap();

    let state = s.state().unwrap();
    let models = &state.parts.iter().find(|i| i.part.key == "lid").unwrap().models;
    let board = root.join("pcb/lamp-1.2 ü.kicad_pcb");
    let found: Vec<_> = models.iter().map(|m| m.board.as_deref().map(Path::new)).collect();
    let own = Some(board.as_path());
    assert_eq!(found, [own, own, None, None, own, None], "one folder up, beside it, not two up, not for STL, the board itself, and none at all");
    assert_eq!(models.iter().map(|m| m.flat).collect::<Vec<_>>(), [false, false, false, false, true, false]);
    assert_eq!(Path::new(&s.board(&BoardOf::Model { part: "lid".into(), n: 0 }).unwrap()), board);
    assert_eq!(s.board(&BoardOf::Model { part: "lid".into(), n: 2 }).unwrap_err(), "That circuit board isn't there.");

    let of = |key: &str| s.board(&BoardOf::Order { order: key.into() });
    assert_eq!(Path::new(&of("WO-001").unwrap()), root.join("pcb/lamp.kicad_sch"));
    assert!(of("WO-002").is_err(), "an order's STEP file is shown by the part it makes");
    #[cfg(unix)]
    {
        std::fs::write(outside.join("x.kicad_pcb"), "").unwrap();
        std::os::unix::fs::symlink(outside.join("x.kicad_pcb"), root.join(format!("{top}.kicad_pcb"))).unwrap();
        assert!(s.board(&BoardOf::Model { part: "lid".into(), n: 5 }).is_err(), "a link out of the repository isn't followed");
    }
    let above = root.with_file_name(format!("{top}.kicad_pcb"));
    std::fs::write(&above, "").unwrap();
    assert!(s.board(&BoardOf::Model { part: "lid".into(), n: 5 }).is_err(), "nor is the folder above it looked in");
    std::fs::remove_file(above).unwrap();
    std::fs::remove_dir_all(outside).unwrap();
}

#[test]
fn only_a_print_file_that_is_there_opens_in_the_slicer() {
    let mut p = plan();
    p.parts.iter_mut().find(|i| i.key == "box").unwrap().design_files =
        ["a/box.step", "a/box 1.2 ü.3MF", "a/box.stl", "a/gone.3mf"].map(|f| DesignFile { file: f.into(), parts: vec![] }).into();
    p.parts.iter_mut().find(|i| i.key == "lid").unwrap().design_files = vec![DesignFile { file: "a/box.stl".into(), parts: vec![] }];
    p.orders[0].file = "a/box 1.2 ü.3MF".into();
    p.orders[1].file = "a/box.step".into();
    let s = keep(&p);
    let root = s.path().parent().unwrap().to_path_buf();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("a")).unwrap();
    for file in ["a/box.step", "a/box 1.2 ü.3MF", "a/box.stl"] {
        std::fs::write(root.join(file), "").unwrap();
    }
    let state = s.state().unwrap();
    let prints = |key: &str| state.parts.iter().find(|i| i.part.key == key).unwrap().models.iter().map(|m| m.print).collect::<Vec<_>>();
    assert_eq!((prints("box"), prints("lid")), (vec![false, true, true, true], vec![false]), "nobody prints a part that is bought");

    let order = |key: &str| s.print(&serde_json::from_value(json!({ "order": key })).unwrap());
    let part = |n: usize| s.print(&serde_json::from_value(json!({ "part": "box", "n": n })).unwrap());
    let file = root.join("a/box 1.2 ü.3MF");
    assert_eq!((Path::new(&order("WO-001").unwrap()), Path::new(&part(1).unwrap())), (file.as_path(), file.as_path()));
    assert!([order("WO-002"), part(0), part(3)].iter().all(Result::is_err), "a STEP file, and one that is gone");

    std::fs::remove_file(&file).unwrap();
    assert!(order("WO-001").is_err());
    #[cfg(unix)]
    {
        let outside = root.with_file_name(format!("{}-outside.3mf", root.file_name().unwrap().to_string_lossy()));
        std::fs::write(&outside, "").unwrap();
        std::os::unix::fs::symlink(&outside, &file).unwrap();
        assert!(order("WO-001").is_err(), "a link out of the repository isn't followed");
        std::fs::remove_file(outside).unwrap();
    }

    // The trial piece is printed before the release gives the order its file.
    let mut s = drawn();
    s.make(revision("The first", &FILES), false).unwrap();
    let kept = |file: &str| s.print(&serde_json::from_value(json!({ "part": "box", "revision": 1, "file": file })).unwrap());
    assert!(kept("box.3mf").unwrap().ends_with("box.3mf") && kept("box.step").is_err());
}

#[test]
fn the_project_beside_a_design_is_found_from_the_design() {
    let s = store(&plan());
    let root = s.path().parent().unwrap().to_path_buf();
    std::fs::create_dir_all(root.join("frame/drawings")).unwrap();
    assert_eq!(project::near(&root.join("frame")), None, "that isn't a repository");
    std::fs::create_dir(root.join(".git")).unwrap();
    for from in ["", "frame/drawings", "project", "project/orders"] {
        assert_eq!(project::near(&root.join(from)).as_deref(), Some(s.path()), "{from}");
    }
    std::fs::create_dir(root.join("other")).unwrap();
    std::fs::write(root.join("other/jobview.toml"), "").unwrap();
    assert_eq!(project::near(&root), None, "which of the two?");
    assert_eq!(project::near(&root.join("project")).as_deref(), Some(s.path()));
}

#[test]
fn a_total_says_whether_it_is_complete() {
    let mut s = store(&plan());
    let money = s.state().unwrap().money;
    assert!(money.to_spend_complete && money.spent_complete);
    let now = s.change(Change::Price { part: "lid".into(), price: None, shop: String::new(), url: String::new() }).unwrap();
    assert!(!now.money.to_spend_complete && now.money.unpriced == 1);
    let lines = vec![Bought { part: "lid".into(), packs: 2.0, paid: None, shop: String::new() }];
    let now = s.change(Change::Buy { lines, date: "2026-12-23".into(), arrived: false }).unwrap();
    assert!(now.money.to_spend_complete && !now.money.spent_complete);
}

// ------------------------------------------------------------------ the files

/// Every file of the project, and its text.
fn files(s: &Store) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn look(dir: &Path, at: &str, all: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let name = format!("{at}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() { look(&e.path(), &format!("{name}/"), all) } else { _ = all.insert(name, std::fs::read(e.path()).unwrap()) }
        }
    }
    let mut all = Default::default();
    look(s.path(), "", &mut all);
    all
}

fn write(s: &Store, name: &str, text: &str) {
    std::fs::write(s.path().join(name), text).unwrap();
}

fn text(s: &Store, name: &str) -> String {
    std::fs::read_to_string(s.path().join(name)).unwrap()
}

/// A project with something in every field there is.
fn full() -> Kept {
    let mut p = plan();
    p.parts[0] = Part {
        mpn: "ISO 4762 \"M3\"".into(),
        unit: "m".into(),
        pack: 0.5,
        do_not_order_before: Some("WO-001".into()),
        shared: true,
        comments: "Two lines,\nwith a \\ and \"\"\"quotes\"\"\" and '''more'''\n\n```\ncode\n```\n\ttab × £ 🙂".into(),
        sources: vec![
            Source { shop: "Shop".into(), url: "https://example.com/a?b=c&d=%20#e".into(), price: Some(0.1 + 0.2), currency: "USD".into(), checked_on: "2026-12-01".into(), id: 0 },
            Source { price: Some(1e-7), currency: POUNDS.into(), ..Default::default() },
        ],
        design_files: vec![DesignFile { file: "panel/face 1.step".into(), parts: vec!["face".into(), "=x".into()] }],
        ..p.parts[0].clone()
    };
    p.parts[1].searched = Some(Search { on: "2026-12-02".into(), note: String::new() });
    p.parts[2].retired = true;
    p.parts[2].replaced_by = Some("lid".into());
    p.parts[3].trial = true;
    let o = &mut p.orders[0];
    (o.status, o.started_on, o.done_on) = (Some(Progress::Done), Some("2026-12-03".into()), Some("2028-02-29".into()));
    (o.file, o.hold, o.comments) = ("a.md".into(), "Not \nyet".into(), "\n\nleading".into());
    o.steps = vec![Step { text: "One\nand a half".into(), done: true }, Step { text: "[[steps]]".into(), done: false }];
    // Keys that mean something in TOML, or are the names of fields.
    for (key, quantity) in [("quantity", 1.0), ("pack", 1.0), ("a.b = \"c\"".trim_matches('"'), 1.0 / 3.0), ("M3 × 20 mm, [x] #1", 2.0)] {
        let key = key.replace('"', "'");
        o.needs.insert(key.clone(), quantity);
        p.parts.push(Part { key: key.clone(), name: key, category: "Things".into(), pack: 1.0, ..Default::default() });
    }
    p.purchases = vec![
        Purchase { id: 0, part: "lid".into(), quantity: 1.0, paid: Some(0.0), shop: String::new(), ordered_on: "2026-12-01".into(), arrived_on: None },
        Purchase { id: 0, part: "gone".into(), quantity: 2.5, paid: None, shop: "Shop".into(), ordered_on: "2026-12-01".into(), arrived_on: Some("2026-12-02".into()) },
    ];
    keep(&p)
}

#[test]
fn what_is_read_and_written_again_is_the_same_text() {
    for s in [full(), observatory(), with_design()] {
        let (project, _) = s.folder.read().unwrap();
        let again = keep(&project);
        assert_eq!(files(&again), files(&s));
        assert_eq!(again.folder.read().unwrap().0, project);
    }
    let s = full();
    let order = text(&s, "orders/WO-001.toml");
    assert!(order.contains("comments = \"\"\"\n") && !order.contains("key =") && !order.contains("= \"\"\n"), "{order}");
    let parts = text(&s, "parts.toml");
    assert!(parts.contains("Two lines,\nwith a") && !parts.contains("made = false") && !parts.contains("GBP") && !parts.contains("id ="), "{parts}");
}

#[test]
fn a_small_change_touches_only_its_own_file() {
    let mut s = observatory();
    // Somebody laid this one out by hand.
    let by_hand = format!("# mine\n{}", text(&s, "orders/WO-007.toml").replace(" = ", "   =   "));
    write(&s, "orders/WO-007.toml", &by_hand);
    let differ = |before: &std::collections::BTreeMap<String, Vec<u8>>, s: &Store| {
        let now = files(s);
        now.iter().filter(|(k, v)| before.get(*k) != Some(v)).map(|(k, _)| k.clone()).chain(before.keys().filter(|k| !now.contains_key(*k)).cloned()).collect::<Vec<_>>()
    };
    let before = files(&s);
    s.change(Change::Start { order: "WO-001".into() }).unwrap();
    assert_eq!(differ(&before, &s), ["orders/WO-001.toml"]);
    let lines = |t: &[u8]| String::from_utf8_lossy(t).lines().map(String::from).collect::<HashSet<_>>();
    let after = files(&s);
    assert_eq!(lines(&after["orders/WO-001.toml"]).difference(&lines(&before["orders/WO-001.toml"])).count(), 2, "status and started_on");
    let before = files(&s);
    buy(&mut s, "gpu", 1.0);
    assert_eq!(differ(&before, &s), ["purchases.toml"]);
    let before = files(&s);
    done(&mut s, json!([{ "do": "add_order", "name": "Look", "stage": "Panels", "steps": ["Look."] }]));
    assert_eq!(differ(&before, &s), ["jobview.toml", &format!("orders/WO-{:03}.toml", made_up().orders.len() + 1)]);
    assert_eq!(text(&s, "orders/WO-007.toml"), by_hand);
}

#[test]
fn a_kind_makes_the_project_one_for_newer_versions() {
    let mut s = store(&plan());
    let kind = |s: &Kept, key: &str| s.state().unwrap().orders.iter().find(|o| o.order.key == key).unwrap().order.kind;
    let change = |kind: Value| json!([{ "do": "change_order", "order": "WO-001", "kind": kind }]);
    done(&mut s, json!([{ "do": "add_order", "name": "Look", "stage": "Work", "steps": ["Look."] }]));
    assert!(text(&s, "jobview.toml").contains("format = 1"), "an older JobView can still open it");
    assert_eq!(kind(&s, "WO-001"), None);

    let before = files(&s);
    assert_eq!(done(&mut s, change(json!("print"))).says, ["WO-001 Make box: kind print"]);
    let mut changed: Vec<_> = files(&s).into_iter().filter(|(n, t)| before.get(n) != Some(t)).map(|(n, _)| n).collect();
    changed.sort();
    assert_eq!(changed, ["jobview.toml", "orders/WO-001.toml"]);
    assert!(text(&s, "jobview.toml").contains("format = 2") && text(&s, "orders/WO-001.toml").contains("kind = \"print\""));
    assert_eq!(kind(&s, "WO-001"), Some(Kind::Print));

    let new = done(&mut s, json!([{ "do": "add_order", "name": "Test it", "stage": "Work", "kind": "check", "steps": ["Test it."] }]));
    assert_eq!((new.says.join(""), kind(&s, "WO-004")), ("New works order WO-004 Test it, in Work, kind check".into(), Some(Kind::Check)));
    assert_eq!(done(&mut s, change(Value::Null)).says, ["WO-001 Make box: no kind"]);
    assert_eq!(kind(&s, "WO-001"), None);
    assert!(!text(&s, "orders/WO-001.toml").contains("kind"));
    assert!(serde_json::from_value::<Vec<Edit>>(change(json!("saw"))).is_err());
}

#[test]
fn a_part_says_what_it_fits_on_a_board() {
    let mut s = store(&plan());
    let r10k = json!({ "value": " 10k ", "footprint": "lib:R_0603" });
    let d = done(&mut s, json!([{ "do": "change_part", "part": "Screw", "fits": [r10k, r10k, { "footprint": "lib:Plug" }] }]));
    assert_eq!(d.says, ["Screw: fits 10k lib:R_0603, lib:Plug"]);
    assert!(text(&s, "jobview.toml").contains("format = 3"), "an older JobView can't read it");
    assert!(text(&s, "parts.toml").contains("footprint = \"lib:Plug\""));
    let new = json!({ "do": "add_part", "name": "Ohm", "category": "Things", "fits": [r10k] });
    assert_eq!(part(&done(&mut s, json!([new])).state, "Ohm").part.fits[0].value, "10k");
    assert_eq!(done(&mut s, json!([{ "do": "change_part", "part": "Screw", "fits": [] }])).says, ["Screw: fits nowhere on a board"]);
    assert!(refused(&mut s, json!([{ "do": "change_part", "part": "Screw", "fits": [{ "value": "10k", "footprint": " " }] }])).contains("on which footprint 10k goes"));
    assert!(refused(&mut s, json!([{ "do": "change_part", "part": "Box", "fits": [r10k] }])).contains("is made"));
}

/// As the page and the MCP server send them.
fn design(what: Value) -> Change {
    serde_json::from_value(json!({ "do": "design", "part": "Box", "changes": what })).unwrap()
}

/// The files that aren't as they were.
fn written(before: &std::collections::BTreeMap<String, Vec<u8>>, s: &Store) -> Vec<String> {
    files(s).into_iter().filter(|(name, text)| before.get(name) != Some(text)).map(|(name, _)| name).collect()
}

/// A box with a design in which one of everything is settled, and one is open.
fn with_design() -> Kept {
    let mut s = store(&plan());
    s.make(serde_json::from_value(json!({ "do": "start_design", "part": "box" })).unwrap(), false).unwrap();
    let all = json!([
        { "do": "add_requirement", "text": "It holds four\nscrews", "source": "the user" },
        { "do": "add_requirement", "text": "It fits a shelf" },
        { "do": "add_finding", "question": "How long is a screw?", "answer": "12 mm", "source": "its \"drawing\"" },
        { "do": "add_finding", "question": "How heavy is it?" },
        { "do": "add_decision", "question": "Round or square?", "options": [{ "name": "Round" }, { "name": "Square", "about": "Stacks" }] },
        { "do": "decide", "decision": "d1", "chosen": "square", "why": "It stacks" },
        { "do": "add_decision", "question": "A handle?" },
    ]);
    s.make(design(all), false).unwrap();
    s
}

#[test]
fn a_design_has_a_file_of_its_own() {
    let mut s = store(&plan());
    let before = files(&s);
    s.make(serde_json::from_value(json!({ "do": "start_design", "part": "Box" })).unwrap(), true).unwrap();
    assert_eq!(files(&s), before, "a preview writes nothing");
    let mut s = with_design();
    assert_eq!(written(&before, &s), ["designs/box.toml", "jobview.toml"]);
    assert!(text(&s, "jobview.toml").contains("format = 4"), "an older JobView can't read it");
    assert!(project::is_own("designs/box.toml") && !project::is_own("designs/notes.md") && project::is_own(project::RULES), "it is committed with the rest");
    let d = &s.state().unwrap().designs[0];
    assert_eq!((d.design.part.as_str(), d.phase.to_string(), &d.assumptions[..], d.missing.len()), ("box", "research".into(), &["R2".to_string()][..], 1));
    assert!(d.to_settle.is_empty(), "D1 is decided, and D2 has no options to choose from");
    assert_eq!(d.design.requirements[0].text, "It holds four\nscrews");
    assert_eq!(d.design.decisions[0].decided_on.as_deref(), Some(today().as_str()));

    // The other file of a design isn't touched, so two people can each change one.
    s.make(serde_json::from_value(json!({ "do": "start_design", "part": "Crate" })).unwrap(), false).unwrap();
    let before = files(&s);
    s.make(design(json!([{ "do": "change_finding", "finding": "F2", "not_known": true }])), false).unwrap();
    assert_eq!(written(&before, &s), ["designs/box.toml"]);
    let s = s.state().unwrap();
    assert_eq!(s.designs.iter().map(|d| (d.design.part.as_str(), d.phase.to_string())).collect::<Vec<_>>(), [("box", "decisions".into()), ("crate", "requirements".into())]);
    assert_eq!(s.designs[0].missing, ["D2 A handle? No options yet"]);
}

#[test]
fn a_design_refuses_what_has_no_ground() {
    let mut s = with_design();
    let before = files(&s);
    let good = json!({ "do": "add_requirement", "text": "It is blue" });
    for (bad, why) in [
        (json!({ "do": "add_finding", "question": "How wide is it?", "answer": "15 mm" }), "Where is the answer from?"),
        (json!({ "do": "add_finding", "question": "How wide?", "answer": "15 mm", "source": "a guess", "not_known": true }), "can't be marked as not known"),
        (json!({ "do": "add_requirement", "text": " " }), "can't be empty"),
        (json!({ "do": "change_requirement", "requirement": "R9", "text": "x" }), "There is no requirement R9"),
        (json!({ "do": "change_requirement", "requirement": "R1", "source": "the user" }), "R1 says that already"),
        (json!({ "do": "decide", "decision": "D2", "chosen": "Yes", "why": "x" }), "isn't an option of D2"),
        (json!({ "do": "decide", "decision": "D1", "chosen": "Round", "why": "x" }), "D1 is decided: Square. Reopen it first."),
        (json!({ "do": "change_decision", "decision": "D1", "question": "x" }), "Reopen it first"),
        (json!({ "do": "change_decision", "decision": "D2", "options": [{ "name": "Yes" }, { "name": "yes" }] }), "there twice"),
        (json!({ "do": "reopen", "decision": "D2" }), "open already"),
        (json!({ "do": "remove", "key": "F7" }), "There is no F7"),
    ] {
        let e = s.make(design(json!([good, bad])), false).unwrap_err();
        assert!(e.starts_with("Change 2 of 2: ") && e.contains(why), "{why}: {e}");
    }
    assert_eq!(files(&s), before, "all of a call or nothing");
    let start = |part: &str| serde_json::from_value::<Change>(json!({ "do": "start_design", "part": part })).unwrap();
    assert!(s.make(start("Box"), false).unwrap_err().contains("has a design already"));
    assert!(s.make(start("Lid"), false).unwrap_err().contains("is bought"));
}

#[test]
fn a_design_is_corrected() {
    let mut s = with_design();
    let changes = json!([
        { "do": "remove", "key": "r2" },
        { "do": "add_requirement", "text": "It is blue" },
        { "do": "change_finding", "finding": "F2", "not_known": true },
        { "do": "change_finding", "finding": "F2", "answer": "80 g", "source": "the scales" },
        { "do": "change_requirement", "requirement": "R3", "source": "the user" },
        { "do": "reopen", "decision": "D1" },
    ]);
    let d = s.make(design(changes), false).unwrap();
    assert_eq!(
        d.says,
        [
            "R2 removed",
            "R3 added: It is blue, an assumption",
            "F2: How heavy is it? Not known",
            "F2: How heavy is it? 80 g, from the scales",
            "R3: It is blue, from the user",
            "D1 is open again: Round or square? It was Square.",
        ]
    );
    let d = &d.state.designs[0];
    assert_eq!(d.to_settle, ["D1"]);
    assert_eq!((d.phase.to_string(), d.missing.len(), d.assumptions.len(), d.not_known.len()), ("decisions".into(), 2, 0, 0));
    assert!(!text(&s, "designs/box.toml").contains("It stacks"));
}

/// A file of `tests/data`, as one of the design.
fn sample(s: &Kept, from: &str, to: &str) {
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(from), s.path().parent().unwrap().join(to)).unwrap();
}

/// A box in a repository, with a design in which no question is open, and all that its print takes.
pub(crate) fn drawn() -> Kept {
    let mut s = store(&plan());
    let repository = s.path().parent().unwrap().to_path_buf();
    std::fs::create_dir(repository.join(".git")).unwrap();
    for (name, says) in [("box.py", "draw()"), ("box.stl", "first")] {
        std::fs::write(repository.join(name), says).unwrap();
    }
    sample(&s, "good.step", "box.step");
    sample(&s, "good.3mf", "box.3mf");
    for (part, packs) in [("screw", 9.0), ("lid", 2.0), ("glue", 1.0)] {
        buy(&mut s, part, packs);
    }
    done(&mut s, json!([{ "do": "change_order", "order": "WO-001", "kind": "print" }, { "do": "set_printer", "name": "Large one", "size": [250, 210, 220] }]));
    s.make(serde_json::from_value(json!({ "do": "start_design", "part": "box" })).unwrap(), false).unwrap();
    s.make(design(json!([{ "do": "add_requirement", "text": "It closes" }, { "do": "add_finding", "question": "How wide?", "answer": "9 mm", "source": "the user" }])), false)
        .unwrap();
    s
}

fn revision(what: &str, files: &[&str]) -> Change {
    design(json!([{ "do": "add_revision", "what": what, "files": files }]))
}

fn review(revision: u32, approved: bool, comment: &str) -> Change {
    serde_json::from_value(json!({ "do": "review", "part": "box", "revision": revision, "approved": approved, "comment": comment })).unwrap()
}

const FILES: [&str; 4] = ["box.py", "box.step", "box.3mf", "box.stl"];

#[test]
fn an_order_starts_only_once_the_user_has_approved_the_files() {
    let mut s = drawn();
    let file = |s: &Kept, name: &str, says: &str| std::fs::write(s.path().parent().unwrap().join(name), says).unwrap();
    let stands = |s: &Kept| {
        let state = s.state().unwrap();
        (state.designs[0].phase.to_string(), order(&state, "WO-001").status)
    };
    let start = || Change::Start { order: "WO-001".into() };
    assert_eq!(stands(&s), ("model".into(), Status::Waiting));
    let state = s.state().unwrap();
    assert_eq!(order(&state, "WO-001").waits, [Wait::Design { part: "box".into() }], "and for nothing else");
    assert_eq!((state.money.undesigned, state.money.to_spend_complete, part(&state, "crate").cost.undesigned), (1, false, 1), "it may still take something else");
    assert!(s.change(start()).is_err());

    s.make(revision("The first", &FILES), false).unwrap();
    assert_eq!((stands(&s), s.state().unwrap().designs[0].to_review), (("review".into(), Status::Waiting), Some(1)));
    assert!(s.change(start()).is_err());
    let state = s.change(review(1, true, "")).unwrap();
    let r = &state.designs[0].design.revisions[0];
    assert_eq!((r.reviewed_on.as_deref(), stands(&s)), (Some(today().as_str()), ("trial piece".into(), Status::Ready)));
    assert_eq!((state.money.undesigned, part(&state, "crate").cost.undesigned), (0, 0));

    // Each of its files counts, and one that is as it was again is approved again.
    for name in FILES {
        let was = std::fs::read(s.path().parent().unwrap().join(name)).unwrap();
        let version = s.version();
        file(&s, name, "something else");
        assert_ne!(s.version(), version, "an open window hears of it");
        assert_eq!((stands(&s), s.state().unwrap().designs[0].changed.join("")), (("model".into(), Status::Waiting), name.into()));
        assert!(s.change(start()).is_err());
        assert!(s.change(review(1, true, "")).unwrap_err().contains("has to be a new revision"));
        std::fs::remove_file(s.path().parent().unwrap().join(name)).unwrap();
        assert_eq!(stands(&s).1, Status::Waiting, "gone");
        std::fs::write(s.path().parent().unwrap().join(name), was).unwrap();
        assert_eq!(stands(&s).1, Status::Ready);
    }
    // A question that comes up later holds it up too.
    s.make(design(json!([{ "do": "add_finding", "question": "How heavy?" }])), false).unwrap();
    assert_eq!(stands(&s), ("research".into(), Status::Waiting));
    s.make(design(json!([{ "do": "remove", "key": "F2" }])), false).unwrap();
    s.change(start()).unwrap();

    // One that was started stays so, and is pointed out.
    file(&s, "box.py", "draw(2)");
    let state = s.state().unwrap();
    assert_eq!(order(&state, "WO-001").status, Status::Started);
    assert!(state.problems.iter().any(|p| p.soft && p.text == "WO-001 Make box has been started, but the design of Box isn't approved."), "{:?}", state.problems);
    assert_eq!(order(&state, "WO-002").waits, [Wait::Part { part: "box".into(), short: 2.0, coming: 0.0 }], "an order of a part without a design is as before");
}

#[test]
fn a_revision_is_refused_if_it_cant_be_looked_at_or_says_nothing_new() {
    let mut s = drawn();
    let refused = |s: &mut Kept, c: Change| s.make(c, false).unwrap_err();
    assert!(refused(&mut s, revision("x", &["box.py", "box.step"])).contains("lacks a 3MF print file"));
    assert!(refused(&mut s, revision("x", &["box.step", "box.3mf"])).contains("lacks the source that it is drawn from"));
    assert!(refused(&mut s, revision("x", &["box.py", "gone.step"])).contains("no file gone.step"));
    assert!(refused(&mut s, revision(" ", &FILES)).contains("can't be empty"));
    s.make(design(json!([{ "do": "add_decision", "question": "A handle?" }])), false).unwrap();
    assert!(refused(&mut s, revision("x", &FILES)).contains("in the phase decisions. D1 A handle? No options yet"));
    s.make(design(json!([{ "do": "remove", "key": "D1" }])), false).unwrap();
    assert!(refused(&mut s, review(1, true, "")).contains("isn't the newest"));

    s.make(revision("The first", &FILES), false).unwrap();
    assert!(refused(&mut s, revision("Again", &FILES)).contains("as they were in revision 1"));
    assert!(refused(&mut s, review(1, false, " ")).contains("What has to be different can't be empty"));
    s.make(review(1, false, "Thicker walls"), false).unwrap();
    let d = &s.state().unwrap().designs[0];
    assert_eq!((d.phase.to_string(), d.missing.join("")), ("model".into(), "A new revision: 1 was sent back. Thicker walls".into()));
    // By mistake.
    s.make(review(1, true, ""), false).unwrap();
    assert!(refused(&mut s, review(1, true, "")).contains("approved already"));

    std::fs::write(s.path().parent().unwrap().join("box.stl"), "second").unwrap();
    s.make(revision("Thicker walls", &FILES), false).unwrap();
    assert!(refused(&mut s, review(1, true, "")).contains("Revision 1 isn't the newest"), "it was looked at before the second was there");
    let good = text(&s, "designs/box.toml");
    write(&s, "designs/box.toml", &good.replacen("number = 2", "number = 3", 1));
    let e = s.state().unwrap_err();
    assert!(e.contains("revision 3 should have the number 2") && !e.contains("line 1:"), "{e}");
}

fn report(test: &str, outcome: &str, says: &str) -> Change {
    design(json!([{ "do": "report_check", "test": test, "outcome": outcome, "says": says }]))
}

/// The phase, and how each test of the newest revision went.
fn tests_of(s: &Kept) -> (String, Vec<String>) {
    let d = &s.state().unwrap().designs[0];
    let ran = |c: &project::CheckView| c.check.as_ref().map_or("not tested".into(), |c| format!("{:?} by {:?}", c.outcome, c.by));
    (d.phase.to_string(), d.checks.iter().map(ran).collect())
}

#[test]
fn a_file_with_an_open_or_nameless_body_cant_go_to_review_as_passed() {
    const FINE: &str = "Passed by JobView";
    for (file, at, says) in [
        ("open.step", 1, "Its bodies are closed: failed, JobView tested it. Open: flap"),
        ("nameless.step", 2, "Each body has a name: failed, JobView tested it. Without a name: Product 3"),
    ] {
        let mut s = drawn();
        sample(&s, file, "box.step");
        let done = s.make(revision("The first", &FILES), false).unwrap();
        assert_eq!(done.says, [format!("Revision 1 added. The user can't approve it yet. {says}")]);
        let mut all = vec![FINE.to_string(); 4];
        all[at] = "Failed by JobView".into();
        assert_eq!(tests_of(&s), ("checks".into(), all));
        assert_eq!(s.state().unwrap().designs[0].to_review, None);
        assert!(s.change(review(1, true, "")).unwrap_err().contains("can't be approved yet"));
        assert!(s.change(Change::Start { order: "WO-001".into() }).is_err());
        // Saying so doesn't make it right.
        let test = ["opens", "closed", "named"][at];
        let e = s.make(report(test, "passed", "I looked"), false).unwrap_err();
        assert!(e.contains("JobView tests that itself") && e.contains("It failed"), "{e}");
        // Put right, it can.
        sample(&s, "good.step", "box.step");
        s.make(revision("Put right", &FILES), false).unwrap();
        assert_eq!(tests_of(&s), ("review".into(), vec![FINE.to_string(); 4]));
    }
}

#[test]
fn what_is_assumed_keeps_what_jobview_found_beside_it() {
    let mut s = drawn();
    sample(&s, "open.step", "box.step");
    s.make(revision("The first", &FILES), false).unwrap();
    assert!(s.make(report("closed", "assumed", " "), false).unwrap_err().contains("Why it is assumed"));
    assert!(s.make(report("clear", "passed", "I looked"), false).unwrap_err().contains("isn't tested on a part"));
    let done = s.make(report("closed", "assumed", "The flap is only there to look at"), false).unwrap();
    assert!(done.says[0].starts_with("Its bodies are closed: assumed. It waits for the user"), "{:?}", done.says);
    let check = s.state().unwrap().designs[0].checks[1].check.clone().unwrap();
    assert_eq!((check.says.as_str(), check.despite.as_str()), ("The flap is only there to look at", "Open: flap"));
    // Testing it again leaves the reason.
    s.make(design(json!([{ "do": "run_checks" }])), false).unwrap();
    assert_eq!(tests_of(&s).1[1], "Assumed by Claude");
    // What the user approved was without this.
    s.make(review(1, true, ""), false).unwrap();
    let done = s.make(report("closed", "assumed", "Something else"), false).unwrap();
    assert!(done.says[0].contains("The user's approval was for before that"), "{:?}", done.says);
    assert_eq!(tests_of(&s).0, "review");
    s.make(review(1, false, "Close it"), false).unwrap();
    assert!(s.make(report("closed", "assumed", "No"), false).unwrap_err().contains("was sent back"));
}

#[test]
fn what_jobview_cant_test_is_reported_until_it_can() {
    let mut s = drawn();
    let mut p = s.folder.read().unwrap();
    let was = p.0.clone();
    p.0.about.printer = None;
    s.folder.write(&was, &p.0, &p.1).unwrap();
    s.make(revision("The first", &FILES), false).unwrap();
    let stands = |s: &Kept| (tests_of(s).0, tests_of(s).1[3].clone());
    assert_eq!(stands(&s), ("checks".into(), "not tested".into()));
    s.make(report("fits", "failed", "The lid is 200 mm wide"), false).unwrap();
    assert_eq!(stands(&s), ("checks".into(), "Failed by Claude".into()));
    s.make(report("fits", "passed", "The user has a larger printer"), false).unwrap();
    assert_eq!(stands(&s), ("review".into(), "Passed by Claude".into()));
    // Now JobView knows the printer, and what it finds itself counts.
    assert!(refused(&mut s, json!([{ "do": "set_printer", "name": "Small one", "size": [180, 0, 180] }])).contains("more than 0"));
    done(&mut s, json!([{ "do": "set_printer", "name": "Small one", "size": [180, 180, 180] }]));
    s.make(design(json!([{ "do": "run_checks" }])), false).unwrap();
    assert_eq!(stands(&s), ("checks".into(), "Failed by JobView".into()));
    assert!(s.state().unwrap().designs[0].missing[0].contains("Too large for the Small one, 180 × 180 × 180 mm: lid is 200 × 30 × 2 mm"));
    assert!(text(&s, "jobview.toml").contains("format = 5"));
    // Another file is another revision.
    std::fs::write(s.path().parent().unwrap().join("box.py"), "draw(2)").unwrap();
    assert!(s.make(design(json!([{ "do": "run_checks" }])), false).unwrap_err().contains("box.py changed"));
}

fn tried(outcome: &str, says: &str, measured: Value) -> Change {
    design(json!([{ "do": "record_trial", "outcome": outcome, "says": says, "measured": measured }]))
}

/// Of the box: its phase, what the order that makes it stands at, and its design files.
fn made(s: &State) -> (String, Status, Vec<(String, Vec<String>)>) {
    let files = part(s, "Box").models.iter().map(|m| (m.name.clone(), m.parts.clone())).collect();
    (s.designs[0].phase.to_string(), order(s, "WO-001").status, files)
}

/// From the first requirement, in `drawn`, to a finished works order, with one failed trial on the way.
#[test]
fn a_design_is_released_once_its_trial_piece_is_right() {
    let mut s = drawn();
    let refused = |s: &mut Kept, c: Change| s.make(c, false).unwrap_err();
    let start = || Change::Start { order: "WO-001".into() };
    let tick = || Change::Step { order: "WO-001".into(), step: "Do it".into(), done: true };
    assert!(refused(&mut s, tried("passed", "Fine", json!([]))).contains("no revision to test"));
    s.make(revision("The first", &FILES), false).unwrap();
    assert!(refused(&mut s, tried("passed", "Fine", json!([]))).contains("hasn't approved revision 1"));
    let now = s.change(review(1, true, "")).unwrap();
    assert_eq!((made(&now), now.designs[0].to_try), (("trial piece".into(), Status::Ready, vec![]), Some(1)));
    assert_eq!(now.designs[0].missing.len(), 2, "how it went, and R1");
    let about_box = |s: &State| s.problems.iter().filter(|p| p.part.as_deref() == Some("box") || p.order.as_deref() == Some("WO-001")).map(|p| p.text.clone()).collect::<Vec<_>>();
    assert!(!about_box(&now).iter().any(|p| p.contains("file") || p.contains("STEP")), "its files aren't settled yet: {:?}", about_box(&now));

    // It doesn't close, so it has to be made again from another revision.
    s.change(start()).unwrap();
    s.change(tick()).unwrap();
    s.change(Change::Finish { order: "WO-001".into() }).unwrap();
    assert!(refused(&mut s, tried("failed", " ", json!([]))).contains("What was measured and seen can't be empty"));
    let done = s.make(tried("failed", "The lid is 0.4 mm too wide", json!([])), false).unwrap();
    assert_eq!(done.says, ["The trial piece of revision 1 failed. The design needs a new revision", "WO-001 Make box is back to not started, with none of its steps ticked"]);
    assert_eq!(made(&done.state), ("model".into(), Status::Waiting, vec![]));
    assert!(!order(&done.state, "WO-001").order.steps[0].done);
    assert_eq!(done.state.designs[0].missing, ["A new revision: the trial piece of 1 failed. The lid is 0.4 mm too wide"]);

    std::fs::write(s.path().parent().unwrap().join("box.py"), "draw(2)").unwrap();
    s.make(revision("A narrower lid", &FILES), false).unwrap();
    s.change(review(2, true, "")).unwrap();
    s.change(start()).unwrap();
    for (bad, why) in [
        (json!([]), "whether this is so too, or ask the user to accept it: R1 It closes"),
        (json!([{ "key": "F1", "found": "9 mm" }]), "F1 is answered already: 9 mm"),
        (json!([{ "key": "R7", "found": "9 mm" }]), "no requirement or finding R7"),
        (json!([{ "key": "R1", "found": " " }]), "What was measured can't be empty"),
    ] {
        let e = refused(&mut s, tried("passed", "It closes", bad));
        assert!(e.contains(why), "{why}: {e}");
    }
    let done = s.make(tried("passed", "It closes", json!([{ "key": "r1", "found": "0.2 mm all round" }])), false).unwrap();
    assert_eq!(
        done.says,
        ["The trial piece of revision 2 is right", "Released: the design files of Box are now box.step, box.3mf", "WO-001 Make box prints box.3mf"],
        "an STL file has no names, so it isn't one"
    );
    let names = ["good", "box", "lid"].map(String::from).to_vec();
    assert_eq!(made(&done.state), ("released".into(), Status::Started, vec![("box.step".into(), names), ("box.3mf".into(), vec![])]));
    assert_eq!(done.state.designs[0].design.requirements[0].source, "the trial piece of revision 2: 0.2 mm all round");
    assert!(text(&s, "jobview.toml").contains("format = 6"), "an older JobView can't read it");
    assert!(refused(&mut s, tried("passed", "It closes", json!([]))).contains("said already"));
    s.change(tick()).unwrap();
    let now = s.change(Change::Finish { order: "WO-001".into() }).unwrap();
    assert_eq!((order(&now, "WO-001").status, now.designs[0].missing.len()), (Status::Done, 0));
}

#[test]
fn only_the_first_order_can_start_before_the_release() {
    let mut s = drawn();
    let another = json!([{ "do": "add_order", "name": "More boxes", "stage": "Work", "kind": "print", "makes": "Box", "steps": ["Print."], "parts": [] }]);
    done(&mut s, another);
    s.make(revision("The first", &FILES), false).unwrap();
    let now = s.change(review(1, true, "")).unwrap();
    let more = |s: &State| order(s, "WO-003").waits.clone();
    assert_eq!((order(&now, "WO-001").status, more(&now)), (Status::Ready, vec![Wait::Trial { part: "box".into() }]));
    // Also once it is made, until somebody says how it is.
    s.change(Change::Start { order: "WO-001".into() }).unwrap();
    s.change(Change::Step { order: "WO-001".into(), step: "Do it".into(), done: true }).unwrap();
    let now = s.change(Change::Finish { order: "WO-001".into() }).unwrap();
    assert_eq!(more(&now), [Wait::Trial { part: "box".into() }]);
    assert!(s.make(tried("skipped", "It is cheap", json!([{ "key": "R1", "found": "x" }])), false).unwrap_err().contains("nothing was measured"));
    let d = s.make(tried("skipped", "It is cheap, says the user", json!([])), false).unwrap();
    assert_eq!(d.says[0], "Revision 1 needs no trial piece. Still assumed: R1 It closes");
    assert_eq!((more(&d.state).len(), d.state.designs[0].assumptions.len()), (0, 1), "the assumption stays in sight");
    let same = |s: &State| s.problems.iter().filter(|p| p.text.contains("print the same file")).count();
    assert_eq!((order(&d.state, "WO-003").order.file.as_str(), same(&d.state)), ("box.3mf", 0), "the first was tried before the second");
    let third = json!([{ "do": "add_order", "name": "Still more", "stage": "Work", "kind": "print", "makes": "Box", "file": "box.3mf", "steps": ["Print."] }]);
    let with_third = s.make(edits(third), true).unwrap().state;
    assert_eq!(same(&with_third), 1, "those two could be one");

    // Something wrong turns up when its boxes are in a crate already.
    s.change(Change::Start { order: "WO-002".into() }).unwrap();
    let d = s.make(tried("failed", "It falls apart", json!([])), false).unwrap();
    assert!(d.says[1].starts_with("WO-001 Make box stays as it is, because WO-002 Make crate has used"), "{:?}", d.says);
    assert_eq!((d.state.designs[0].phase.to_string(), order(&d.state, "WO-001").status, more(&d.state).len()), ("model".into(), Status::Done, 1));
}

#[test]
fn a_release_replaces_only_the_files_of_earlier_revisions() {
    let mut s = drawn();
    let by_hand = json!([
        { "do": "add_model", "part": "Box", "path": "box.stl" },
        { "do": "add_model", "part": "Box", "path": "box.step", "names": ["lid"] },
    ]);
    done(&mut s, by_hand);
    let files = |s: &State| made(s).2.into_iter().map(|(name, parts)| format!("{name} {}", parts.join("+"))).collect::<Vec<_>>();
    s.make(revision("The first", &FILES[..3]), false).unwrap();
    s.change(review(1, true, "")).unwrap();
    let now = s.make(tried("skipped", "The user wants none", json!([])), false).unwrap().state;
    assert_eq!(files(&now), ["box.step lid", "box.3mf ", "box.stl "], "the names that somebody gave stay, and so does what is no file of the design");
    // The next one is called something else.
    for (from, to) in [("good.step", "round.step"), ("good.3mf", "round.3mf")] {
        sample(&s, from, to);
    }
    s.make(revision("Round", &["box.py", "round.step", "round.3mf"]), false).unwrap();
    s.change(review(2, true, "")).unwrap();
    let d = s.make(tried("skipped", "The user wants none", json!([])), false).unwrap();
    assert_eq!(files(&d.state), ["round.step good+box+lid", "round.3mf ", "box.stl "]);
    assert_eq!(order(&d.state, "WO-001").order.file, "round.3mf");
}

#[test]
fn the_revision_before_can_still_be_looked_at() {
    let mut s = drawn();
    let path = |s: &Kept, revision| s.model(&ModelOf::Revision { part: "box".into(), revision, file: "box.stl".into() }).map(|m| m.path.unwrap());
    let says = |s: &Kept, revision| std::fs::read_to_string(path(s, revision).unwrap()).unwrap();
    s.make(revision("The first", &FILES), false).unwrap();
    let design = s.path().parent().unwrap().to_path_buf();
    assert_eq!(path(&s, 1).unwrap(), design.join("box.stl").to_string_lossy());
    for (n, now) in [(2, "second"), (3, "third")] {
        std::fs::write(design.join("box.stl"), now).unwrap();
        s.make(revision("Another", &FILES), false).unwrap();
        assert_eq!(says(&s, n), now);
    }
    assert_eq!(says(&s, 2), "second");
    assert!(path(&s, 1).unwrap_err().contains("this computer has no copy"), "only the last two are kept");
    assert!(!files(&s).keys().any(|f| f.contains("stl")), "and none in the project");
}

#[test]
fn a_design_that_was_edited_by_hand_is_checked() {
    let mut s = with_design();
    let good = text(&s, "designs/box.toml");
    for (from, to, why) in [
        ("key = \"R2\"", "key = \"R1\"", "R1 is there twice"),
        ("key = \"R2\"", "key = \"F2\"", "such as \"R1\""),
        ("key = \"D2\"", "key = \"D2\"\ncolour = \"red\"", "unknown field `colour`"),
    ] {
        let bad = good.replacen(from, to, 1);
        write(&s, "designs/box.toml", &bad);
        let line = bad.lines().zip(good.lines()).position(|(a, b)| a != b).unwrap() + 1;
        let e = s.state().unwrap_err();
        assert!(e.starts_with("designs/box.toml, line ") && e.contains(why), "{e}");
        assert!((line..=line + 1).any(|n| e.contains(&format!("line {n}:"))), "{line} {e}");
    }
    // What can be read and isn't finished is said, and stops nothing.
    write(&s, "designs/box.toml", &good.replacen("chosen = \"Square\"", "chosen = \"Oval\"", 1));
    s.make(design(json!([{ "do": "change_finding", "finding": "F2", "not_known": true }])), false).unwrap();
    assert!(s.state().unwrap().designs[0].missing[0].starts_with("D1 Round or square? What is chosen isn't"));
    write(&s, "designs/nobody.toml", "");
    write(&s, "designs/lid.toml", "");
    let all: Vec<_> = s.state().unwrap().problems.into_iter().map(|p| p.text).collect();
    assert!(all.iter().any(|p| p.contains("designs/nobody.toml is for a part that isn't")) && all.iter().any(|p| p == "Lid has a design, but is bought."), "{all:?}");
}

#[test]
fn a_change_that_breaks_a_rule_is_made_and_said() {
    let mut s = store(&plan());
    let filament = json!({ "do": "add_part", "name": "White", "category": "Things", "material": " PLA ", "orders": [{ "order": "WO-003", "quantity": 5 }] });
    let order = json!({ "do": "add_order", "name": "Print a clip", "stage": "Work", "kind": "print", "hold": "No design", "steps": ["Print it."] });
    let d = done(&mut s, json!([order, filament]));
    assert_eq!(d.doubts, ["WO-003 Print a clip is a print, but doesn't say what it makes."]);
    assert_eq!((part(&d.state, "White").part.material.as_str(), text(&s, "jobview.toml").contains("format = 2")), ("PLA", true));
    let d = done(&mut s, json!([{ "do": "change_part", "part": "White", "material": "" }]));
    assert_eq!((d.says.join(""), d.doubts.join("")), ("White: material none".into(), "WO-003 Print a clip is a print, but takes White, which isn't marked as filament.".into()));
    let d = done(&mut s, json!([{ "do": "change_part", "part": "White", "bare_board": true }]));
    assert_eq!(
        (d.says.join(""), part(&d.state, "White").part.bare_board, d.doubts.len()),
        ("White: a bare circuit board".into(), true, 0),
        "what was wrong before isn't said again"
    );
    assert!(refused(&mut s, json!([{ "do": "change_part", "part": "Box", "material": "PLA" }])).contains("is made"));
}

#[test]
fn a_broken_file_is_named_with_its_line_and_never_written_over() {
    let mut s = full();
    let whole = files(&s);
    for (name, from, to, line, why) in [
        ("orders/WO-001.toml", "stage = \"Work\"", "stage = Work", 4, ""),
        ("orders/WO-001.toml", "stage = \"Work\"", "stage = \"Work\"\ncolour = \"red\"", 5, "unknown field `colour`"),
        ("orders/WO-001.toml", "stage = \"Work\"", "key = \"WO-002\"\nstage = \"Work\"", 4, "unknown field `key`"),
        ("orders/WO-001.toml", "done_on = \"2028-02-29\"", "done_on = \"2027-02-29\"", 0, "isn't a date"),
        ("orders/WO-001.toml", "stage = \"Work\"", "stage = \"Work\"\nkind = \"saw\"", 5, "unknown variant `saw`"),
        ("orders/WO-001.toml", "quantity = 2", "quantity = -2", 0, "more than 0"),
        ("orders/WO-001.toml", "stage = \"Work\"", "stage = \"Work\"\nafter = [\"the frame\"]", 5, "`the frame`: that isn't a works order"),
        ("orders/WO-001.toml", "stage = \"Work\"", "<<<<<<< HEAD\nstage = \"Work\"\n=======\nstage = \"Play\"\n>>>>>>> other", 4, "couldn't merge"),
        ("parts.toml", "https://example.com", "javascript:alert(1)//", 0, "https://"),
        ("parts.toml", "currency = \"USD\"", "currency = \"$\"", 0, "three capital letters"),
        ("parts.toml", "pack = 0.5", "pack = 0.5\nissue = 7", 0, "unknown field `issue`"),
        ("parts.toml", "key = \"glue\"", "key = \"Lid\"", 0, "another part with the key"),
        ("purchases.toml", "part = \"lid\"", "part = \"lid\"\npart = \"lid\"", 0, "duplicate key"),
        ("jobview.toml", "format = 1", "format = 7", 0, "newer version"),
    ] {
        let good = text(&s, name);
        assert!(good.contains(from), "{from} in {good}");
        let bad = good.replacen(from, to, 1);
        write(&s, name, &bad);
        let e = s.state().unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
        if why != "newer version" {
            // On the line of the change, or the one after it that it breaks.
            let first = bad.lines().zip(good.lines()).position(|(a, b)| a != b).unwrap() + 1;
            let near = if line > 0 { line..=line } else { first..=first + 1 };
            assert!(near.clone().any(|n| e.starts_with(&format!("{name}, line {n}: "))), "{near:?} {e}");
        }
        assert_eq!(s.change(Change::Reopen { order: "WO-001".into() }).unwrap_err(), e);
        assert_eq!(text(&s, name), bad, "it stays as somebody wrote it");
        write(&s, name, &good);
    }
    assert_eq!(files(&s), whole);
    assert!(s.state().is_ok(), "right again");
    // Several at once are all named.
    write(&s, "purchases.toml", "x");
    write(&s, "orders/WO-002.toml", "name = 1");
    std::fs::write(s.path().join("orders/WO-9.toml"), [0xff]).unwrap();
    let e = s.state().unwrap_err();
    assert_eq!(e.lines().count(), 3, "{e}");
    assert!(e.contains("named after its number"));
}

#[test]
fn two_programs_write_at_once_and_nothing_is_lost() {
    let s = store(&plan());
    let (path, data) = (s.path().to_path_buf(), s.data.clone());
    std::thread::scope(|threads| {
        for who in ["window", "mcp"] {
            let mut one = Store::open(&path, &data).unwrap();
            threads.spawn(move || {
                for n in 0..15 {
                    let lines = vec![Bought { part: "screw".into(), packs: 1.0, paid: Some(n.into()), shop: who.into() }];
                    one.change(Change::Buy { lines, date: "2027-01-05".into(), arrived: true }).unwrap();
                    one.make(
                        serde_json::from_value(json!({ "do": "edit", "edits": [{ "do": "set_comments", "part": "Lid", "text": format!("{who} {n}"), "add": true }] })).unwrap(),
                        false,
                    )
                    .unwrap();
                }
            });
        }
        // Whoever only reads never sees half of it.
        for _ in 0..50 {
            s.state().unwrap();
        }
    });
    let now = s.state().unwrap();
    assert_eq!((now.purchases.len(), part(&now, "Lid").part.comments.split("\n\n").count()), (30, 30));
}

#[test]
fn an_editor_that_saves_in_between_is_not_written_over() {
    let s = store(&plan());
    let (was, texts) = s.folder.read().unwrap();
    let mut to = was.clone();
    to.orders[0].hold = "Mine".into();
    let theirs = format!("{}\n# just now", text(&s, "orders/WO-001.toml"));
    write(&s, "orders/WO-001.toml", &theirs);
    assert!(s.folder.write(&was, &to, &texts).unwrap_err().contains("changed by another program"));
    assert_eq!(text(&s, "orders/WO-001.toml"), theirs);
}

#[test]
fn stopping_between_two_files_leaves_something_that_can_be_read() {
    let changes = json!([
        { "do": "add_part", "name": "Clip", "category": "Things" },
        { "do": "retire_part", "part": "Lid", "replaced_by": "Clip" },
        { "do": "add_order", "name": "Paint it", "stage": "Work", "steps": ["Paint."], "parts": [{ "part": "Clip", "quantity": 1 }] },
    ]);
    for most in 0.. {
        let s = store(&plan());
        let (was, texts) = s.folder.read().unwrap();
        let to = was.changed(edits(changes.clone()), &*s).unwrap().project;
        let whole = s.folder.write_some(&was, &to, &texts, most).unwrap();
        let now = s.state().unwrap();
        assert!(now.problems.iter().all(|p| p.text.contains("retired") || p.text.contains("takes Clip")), "{most}: {:?}", now.problems);
        // Not finished, but left behind.
        write(&s, "orders/.WO-001.toml.jobview-new", "half of i");
        s.state().unwrap();
        if whole {
            assert!(most >= 4 && s.folder.read().unwrap().0 == to);
            break;
        }
    }
}

#[test]
fn nothing_leads_out_of_the_folder() {
    for bad in ["", ".", "..", "../x", "a/b", "a\\b", "C:", "nul", "Com1.x", ".git", "x ", "x.", "a\nb", &"x".repeat(101)] {
        assert!(!is_key(bad), "{bad:?}");
        let mut p = plan();
        p.parts[0].key = bad.into();
        let dir = folder("escape");
        assert!(Store::create(&dir.join("p"), &dir.join("d"), &p).is_err(), "{bad:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    for good in ["lid", "M3 × 20 mm cap screw", "330 Ω, 0603", "console", "a..b", "com10"] {
        assert!(is_key(good), "{good:?}");
    }
    let s = full();
    for file in ["../x.step", "/etc/x.step", "a/../../x.step", "C:/x.step", "a\\\\b.step"] {
        let good = text(&s, "parts.toml");
        write(&s, "parts.toml", &good.replace("panel/face 1.step", file));
        assert!(s.state().unwrap_err().contains("by its path in the repository"), "{file}");
        write(&s, "parts.toml", &good);
    }
    s.state().unwrap();
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let mut s = store(&plan());
    let out = s.path().parent().unwrap().join("outside");
    std::fs::create_dir_all(&out).unwrap();
    let file = out.join("secret.stl");
    std::fs::write(&file, "theirs").unwrap();
    std::fs::create_dir_all(s.path().join("models/lid")).unwrap();
    symlink(&file, s.path().join("models/lid/lid.stl")).unwrap();
    symlink(&out, s.path().join("models/box")).unwrap();
    assert!(s.state().unwrap().parts.iter().all(|i| i.models.is_empty()));
    // Adding one doesn't write through a link either.
    let own = out.join("own.stl");
    std::fs::write(&own, "mine").unwrap();
    assert!(s.make(edits(json!([{ "do": "add_model", "part": "Box", "path": own }])), false).unwrap_err().contains("is a link"));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    std::fs::rename(s.path().join("orders"), out.join("orders")).unwrap();
    symlink(out.join("orders"), s.path().join("orders")).unwrap();
    assert!(s.state().unwrap_err().contains("orders is a link"));
    std::fs::remove_file(s.path().join("purchases.toml")).ok();
    symlink(&file, s.path().join("purchases.toml")).unwrap();
    assert!(s.state().unwrap_err().contains("purchases.toml is a link"));
}

#[test]
fn a_file_with_windows_line_ends_reads_the_same_and_keeps_them() {
    let mut s = full();
    let before = s.folder.read().unwrap().0;
    for (name, bytes) in files(&s) {
        write(&s, &name, &format!("\u{feff}{}", String::from_utf8(bytes).unwrap().replace('\n', "\r\n")));
    }
    assert_eq!(s.folder.read().unwrap().0, before);
    let old = text(&s, "orders/WO-002.toml");
    done(&mut s, json!([{ "do": "set_comments", "order": "WO-002", "text": "One\nTwo" }]));
    let new = text(&s, "orders/WO-002.toml");
    assert!(new.lines().count() > old.lines().count() && new.matches('\n').count() == new.matches("\r\n").count(), "{new:?}");
    assert_eq!(order(&s.state().unwrap(), "WO-002").order.comments, "One\nTwo");
}

#[test]
fn a_page_that_is_behind_means_nothing_else() {
    let mut s = store(&plan());
    let bought =
        |paid: f64| Change::Buy { lines: vec![Bought { part: "lid".into(), packs: 1.0, paid: Some(paid), shop: String::new() }], date: "2027-01-05".into(), arrived: false };
    s.change(bought(1.0)).unwrap();
    s.change(bought(1.0)).unwrap();
    let old = s.change(bought(2.0)).unwrap().purchases;
    assert_eq!(old.iter().map(|p| p.id).collect::<HashSet<_>>().len(), 3, "also of two that are the same");
    assert!(old.iter().all(|p| p.id > 0 && p.id < 1 << 53));
    s.change(Change::Unbuy { id: old[2].id }).unwrap();
    assert!(s.change(Change::Unbuy { id: old[2].id }).is_err());
    s.change(Change::Arrive { ids: vec![old[1].id], date: "2027-01-06".into() }).unwrap();
    assert!(s.change(Change::Arrive { ids: vec![old[1].id], date: "2027-01-06".into() }).is_err());
    assert_eq!(s.state().unwrap().purchases.iter().filter(|p| p.arrived_on.is_none()).count(), 1);
}

#[test]
fn a_new_project_has_what_is_to_be_made() {
    let dir = folder("start");
    let start = |name: &str, stages: &[&str]| Store::start(&dir.join("p"), &dir.join("data"), name, &stages.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(start(" ", &["Make"]).is_err() && start("Shed", &[" "]).is_err() && start("Shed", &["Make", "make"]).is_err());
    assert!(!dir.join("p").exists());
    std::fs::create_dir_all(dir.join("p/.git")).unwrap();
    let mut s = Kept(start("Garden shed", &["Plan", "Build", ""]), dir.clone());
    let now = s.state().unwrap();
    assert_eq!((now.root.as_str(), &now.stages[..], now.problems.len()), ("garden-shed", &["Plan".to_string(), "Build".into()][..], 0));
    done(&mut s, json!([{ "do": "add_order", "name": "Build it", "stage": "Build", "makes": "Garden shed", "steps": ["Build it."] }]));
    assert!(start("Again", &["Make"]).err().unwrap().contains("isn't empty"));
    assert_eq!(project::around(&s.path().join("orders")), Some(s.path().into()));
    assert!(Store::open(&dir, &dir).err().unwrap().contains("isn't a JobView project"));
}

#[test]
fn a_change_by_hand_is_noticed() {
    let s = store(&plan());
    let mut seen = s.version();
    assert_eq!(s.version(), seen);
    let mut other = |what: &str| {
        let now = s.version();
        assert_ne!(now, seen, "{what}");
        seen = now;
    };
    let good = text(&s, "orders/WO-001.toml");
    write(&s, "orders/WO-001.toml", "broken");
    other("a broken file");
    write(&s, "orders/WO-001.toml", &good);
    other("and its repair");
    write(&s, "orders/WO-003.toml", &good);
    other("a new one");
    std::fs::create_dir_all(s.path().join("models/lid")).unwrap();
    write(&s, "models/lid/lid.stl", "x");
    other("a model");
    std::fs::remove_file(s.path().join("orders/WO-003.toml")).unwrap();
    other("one that is gone");
}

#[test]
fn the_example_in_the_readme_is_read() {
    let readme = include_str!("../../../README.md").replace("\r\n", "\n");
    let example = readme.split("```toml\n").nth(1).unwrap().split("```").next().unwrap();
    let s = store(&plan());
    write(&s, "orders/WO-002.toml", example);
    let now = s.state().unwrap();
    let o = &order(&now, "WO-002").order;
    assert_eq!((o.steps[0].done, o.parts["screws"], o.comments.lines().count()), (true, 48.0, 2));
}

use super::*;
use crate::project::Folder;
use crate::store::tests::{folder, lay_out, observatory};
use rusqlite::params;

fn encode<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

/// The made-up project as an old JobView had it: every part and works order with an issue, and keys from the names.
fn snapshot() -> Snapshot {
    let s = observatory();
    let (p, lines) = (Folder(s.path().into()).read().unwrap().0, s.state().unwrap().lines);
    let key = |number: &String| p.orders.iter().find(|o| o.key == *number).unwrap().name.to_lowercase().replace(' ', "-");
    let item = |(i, n): (&Part, u32)| {
        let first = i.sources.first().cloned().unwrap_or_default();
        Item {
            key: i.key.clone(),
            name: i.name.clone(),
            made: i.made,
            trial: i.trial,
            shared: i.shared,
            category: i.category.clone(),
            mpn: i.mpn.clone(),
            unit: i.unit.clone(),
            pack: i.pack,
            price: first.price,
            price_date: first.checked_on,
            supplier: first.shop,
            url: first.url,
            note: i.comments.clone(),
            issue: Some(n),
            gate: i.do_not_order_before.as_ref().map(key),
            models: i.design_files.iter().map(|m| Model { file: m.file.clone(), parts: m.parts.clone() }).collect(),
            ..Default::default()
        }
    };
    let order = |(o, n): (&Order, u32)| OldOrder {
        key: key(&o.key),
        item: o.makes.clone(),
        qty: o.quantity,
        name: o.name.clone(),
        stage: o.stage.clone(),
        issue: Some(n),
        hold: o.hold.clone(),
        note: o.comments.clone(),
        source: o.file.clone(),
        after: o.after.iter().map(key).collect(),
        parts: o.parts.clone(),
        needs: o.needs.clone(),
        steps: o.steps.iter().map(|s| s.text.clone()).collect(),
    };
    Snapshot {
        name: p.about.name.clone(),
        root: p.about.root.clone(),
        tracker: "https://example.com/issues/".into(),
        stages: p.about.stages.clone(),
        items: p.parts.iter().zip(1..).map(item).collect(),
        lines: lines.iter().map(|l| Line { parent: l.parent.clone(), child: l.child.clone(), qty: l.quantity }).collect(),
        orders: p.orders.iter().zip(1..).map(order).collect(),
    }
}

/// A database as a JobView of that version left it, after the user bought, did and changed things. Later changes to
/// the tables ran on it, as they did when JobView was updated.
fn old(file: &Path, plan: &Snapshot, version: usize) -> Connection {
    let db = Connection::open(file).unwrap();
    db.execute_batch(MIGRATIONS[0]).unwrap();
    db.execute("INSERT INTO plan VALUES (1, ?1)", [encode(plan)]).unwrap();
    for (n, i) in plan.items.iter().enumerate() {
        db.execute("INSERT INTO item VALUES (?1, ?2, ?3)", params![i.key, n as i64, encode(i)]).unwrap();
    }
    for l in &plan.lines {
        db.execute("INSERT INTO line VALUES (?1, ?2, ?3)", params![l.parent, l.child, l.qty]).unwrap();
    }
    for (n, o) in plan.orders.iter().enumerate() {
        db.execute("INSERT INTO works_order VALUES (?1, ?2, 1, ?3)", params![o.key, n as i64, encode(o)]).unwrap();
        db.execute("INSERT INTO order_number (key) VALUES (?1)", [&o.key]).unwrap();
    }
    let priced: Vec<_> = plan.items.iter().filter(|i| !i.made && i.price.is_some() && !i.url.is_empty()).take(2).collect();
    let bare: Vec<_> = plan.items.iter().filter(|i| !i.made && i.price.is_none() && i.supplier.is_empty()).take(4).collect();
    for (item, price, shop, url, on) in [
        // Over what the parts list says, and a price of the list that was taken away.
        (&priced[0].key, Some(12.345), "Shop A", "https://example.com/a?b=1&c=ü", "2026-01-02"),
        (&priced[1].key, None, "", "", "2026-01-03"),
        (&bare[0].key, None, "Shop B", "", "2026-01-04"),
        (&bare[1].key, Some(0.0), "", "", "2026-01-06"),
        (&bare[2].key, Some(0.0123), " Shop D ", "https://example.com/d", "2026-01-07"),
        // Of a part that is gone.
        (&"gone".to_string(), Some(1.0), "Shop E", "", "2026-01-08"),
    ] {
        db.execute("INSERT INTO price VALUES (?1, ?2, ?3, ?4, ?5)", params![item, price, shop, url, on]).unwrap();
    }
    db.execute_batch(
        "INSERT INTO order_state VALUES ('ask-about-the-dome', 'done', '2026-12-01', '2026-12-02', 'They said *yes*' || char(10) || '- 3 weeks'), ('frame-of-the-desk', 'open', NULL, NULL, 'A note'),
            ('design-the-shelf', 'started', '2026-12-04', NULL, ''), ('lost', 'open', NULL, NULL, 'Of an order that was taken off');
         INSERT INTO step_done SELECT 'ask-about-the-dome', j.value FROM works_order o, json_each(o.data, '$.steps') j WHERE o.key = 'ask-about-the-dome';
         INSERT INTO step_done VALUES ('design-the-shelf', 'A step that is gone');
         INSERT INTO order_number VALUES (90, 'lost');
         INSERT INTO purchase VALUES (3, 'gpu', 1, 899.99, 'Shop', '2026-12-03', NULL), (9, 'mouse', 3, NULL, '', '2026-12-02', '2026-12-03'), (10, 'mouse', 3, NULL, '', '2026-12-02', '2026-12-03');
         -- Bought, and then no longer in the plan. Begun, and then no longer in the plan.
         INSERT INTO item SELECT 'own', -1, json_object('key', 'own', 'name', 'My own part', 'pack', 3, 'price', 0.30000000000000004, 'category', 'Other');
         INSERT INTO purchase VALUES (11, 'own', 0.5, 1.5, 'Shop', '2026-12-05', '2026-12-05');
         INSERT INTO works_order VALUES ('mine', 999, 0, '{\"key\":\"mine\",\"name\":\"My own order\",\"stage\":\"Panels\",\"qty\":1.0,\"note\":\"Mind\",\"parts\":{\"own\":0.5},\"steps\":[\"Do it\"]}');
         INSERT INTO order_number VALUES (80, 'mine');
         INSERT INTO order_state VALUES ('mine', 'started', '2026-12-05', NULL, '');",
    )
    .unwrap();
    for (n, step) in MIGRATIONS.iter().enumerate().take(version).skip(1) {
        db.execute_batch(step).unwrap();
        if n == 1 {
            db.execute_batch("INSERT INTO model VALUES (4, 'mouse', 'mouse.stl', 'stl', '2026-12-01'), (5, 'mouse', 'Mouse.STL', 'stl', '2026-12-02'), (6, 'gpu', 'lost.stl', 'stl', '2026-12-02')").unwrap();
            let models = file.with_extension("models");
            std::fs::create_dir_all(&models).unwrap();
            std::fs::write(models.join("4.stl"), "four").unwrap();
            std::fs::write(models.join("5.stl"), "five").unwrap();
        }
        if n == 3 {
            let more = "INSERT INTO source (item, place, shop, url, price, currency, checked_on) VALUES (?1, -1, 'First', '', 7, 'USD', '2026-12-06')";
            db.execute(more, [&priced[0].key]).unwrap();
            db.execute("INSERT INTO searched VALUES (?1, 'Two shops', '2026-12-07')", [&bare[3].key]).unwrap();
        }
    }
    db.pragma_update(None, "user_version", version as i64).unwrap();
    db
}

#[test]
fn a_database_of_each_version_comes_over_whole() {
    let plan = snapshot();
    for version in 1..=MIGRATIONS.len() {
        let dir = folder(&format!("import-{version}"));
        let file = dir.join("jobview.db");
        drop(old(&file, &plan, version));
        let before = std::fs::read(&file).unwrap();
        std::fs::create_dir(dir.join(".git")).unwrap();
        lay_out(&dir);
        let (store, report) = import(&file, &dir.join("project"), &dir.join("data")).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), before, "the old one is only read");
        assert_eq!((report.parts, report.orders, report.purchases, report.models), (plan.items.len() + 1, plan.orders.len() + 1, 4, if version > 1 { 2 } else { 0 }));
        assert_eq!(report.left_out.len(), if version > 1 { 3 } else { 2 }, "{:?}", report.left_out);

        let now = store.state().unwrap();
        assert_eq!(now.problems, [], "version {version}");
        let part = |key: &str| now.parts.iter().find(|i| i.part.key == key).unwrap();
        let order = |n: i64| now.orders.iter().find(|o| o.number == n).unwrap();
        assert!(part("own").part.retired && part("own").bought == 0.5, "only kept because it was bought");
        assert_eq!((order(80).status, order(80).order.comments.as_str()), (Status::Started, "Mind"));
        assert_eq!((part("mouse").bought, now.money.spent), (6.0, 901.49));
        let ask = plan.orders.iter().position(|o| o.key == "ask-about-the-dome").unwrap() as i64 + 1;
        let ask = order(ask);
        assert!(ask.status == Status::Done && ask.order.steps.iter().all(|s| s.done) && ask.order.done_on.as_deref() == Some("2026-12-02"));
        assert!(ask.order.comments.contains("They said \\*yes\\*\n\\- 3 weeks\n\n[#"), "{}", ask.order.comments);
        assert!(ask.order.comments.ends_with(')'));
        // The numbers of what is gone aren't used again.
        assert_eq!(Folder(dir.join("project")).read().unwrap().0.about.last_order, 90);
        if version > 1 {
            assert_eq!(part("mouse").models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Mouse.STL", "mouse (2).stl"]);
        }
        if version == 4 {
            let dollars = now.parts.iter().find(|i| i.sources.first().is_some_and(|s| s.currency == "USD")).unwrap();
            assert_eq!((dollars.sources.len(), dollars.price), (2, None));
            assert!(now.parts.iter().any(|i| i.searched.as_ref().is_some_and(|s| s.note == "Two shops")));
        }
        assert!(import(&file, &dir.join("project"), &dir.join("data")).err().unwrap().contains("isn't empty"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn every_difference_is_found_and_then_nothing_is_left_behind() {
    let dir = folder("import-differs");
    let file = dir.join("jobview.db");
    drop(old(&file, &snapshot(), 4));
    let old = Old::read(&file).unwrap();
    let whole = old.project().unwrap();
    type Fault = (&'static str, fn(&mut Project));
    let faults: Vec<Fault> = vec![
        ("name", |p| p.about.name = "Other".into()),
        ("which parts", |p| _ = p.parts.pop()),
        ("the pack size", |p| p.parts[3].pack += 1.0),
        ("the name, kind", |p| p.parts[3].mpn += "x"),
        ("the shops and prices", |p| p.parts.iter_mut().find(|i| !i.sources.is_empty()).unwrap().sources[0].checked_on = "2020-01-01".into()),
        ("the search", |p| p.parts.iter_mut().for_each(|i| i.searched = None)),
        ("the note or issue", |p| p.parts.iter_mut().find(|i| !i.comments.is_empty()).unwrap().comments.clear()),
        ("the design's model files", |p| _ = p.parts.iter_mut().find(|i| !i.design_files.is_empty()).unwrap().design_files.pop()),
        ("the model files of", |p| _ = p.models.get_mut("mouse").unwrap().pop()),
        ("how many works orders", |p| _ = p.orders.pop()),
        ("the parts of", |p| *p.orders.iter_mut().find(|o| !o.parts.is_empty()).unwrap().parts.values_mut().next().unwrap() += 1.0),
        ("what goes into what", |p| *p.orders.iter_mut().find(|o| !o.parts.is_empty() && o.makes.is_some()).unwrap().parts.values_mut().next().unwrap() += 1.0),
        ("the steps or ticks", |p| p.orders.iter_mut().find(|o| o.status == Some(Progress::Done)).unwrap().steps[0].done = false),
        ("the status or dates", |p| p.orders.iter_mut().find(|o| o.status == Some(Progress::Done)).unwrap().started_on = None),
        ("the notes or issue", |p| p.orders.iter_mut().find(|o| o.comments.contains("](")).unwrap().comments = "Other".into()),
        ("what it waits for", |p| _ = p.orders.iter_mut().find(|o| !o.after.is_empty()).unwrap().after.pop()),
        ("the purchases", |p| p.purchases[0].arrived_on = None),
        ("what was spent", |p| p.purchases.iter_mut().for_each(|b| b.paid = None)),
    ];
    for (n, (what, fault)) in faults.into_iter().enumerate() {
        let mut p = whole.clone();
        fault(&mut p);
        let store = Store::create(&dir.join(format!("p{n}")), &dir.join("data"), &p).unwrap();
        let found = compare(&old, &store.state().unwrap());
        assert!(found.iter().any(|f| f.contains(what)), "{what}: {found:?}");
    }
    // Lines that don't follow from the works orders: refused, and the folder is as it was.
    Connection::open(&file).unwrap().execute("UPDATE line SET qty = qty + 1 WHERE rowid = 5", []).unwrap();
    let to = dir.join("new");
    assert!(import(&file, &to, &dir.join("data")).err().unwrap().contains("what goes into what"));
    assert!(!to.exists());
    std::fs::write(dir.join("text.db"), "not a database, but long enough to be looked at").unwrap();
    assert!(import(&dir.join("text.db"), &to, &dir.join("data")).is_err() && !to.exists());
    Connection::open(&file).unwrap().pragma_update(None, "user_version", 5).unwrap();
    assert!(import(&file, &to, &dir.join("data")).err().unwrap().contains("0.3 or older"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Read by src/markdown.test.ts too, which looks at what the page makes of them.
#[test]
fn plain_notes_look_the_same_as_markdown() {
    let all: Vec<(String, String)> = serde_json::from_str(include_str!("../../tests/notes.json")).unwrap();
    for (plain, markdown) in &all {
        assert_eq!(as_markdown(plain), *markdown, "{plain}");
        assert_eq!(words(&shown(markdown)), words(plain));
    }
    let tracker = "https://example.com/issues/";
    let notes = ["From the plan".to_string(), "Mine".to_string()];
    assert_eq!(comments(&[&notes[0], &notes[1]], Some(111), tracker), "From the plan\n\nMine\n\n[#111](https://example.com/issues/111)");
    assert_eq!((comments(&[&String::new()], Some(5), ""), comments(&[&String::new()], None, tracker)), ("Issue #5".into(), String::new()));
}

#[test]
fn keys_become_names_of_folders_and_stay_apart() {
    let old: Vec<String> = ["Resistor: 5 kΩ", "Resistor 5 kΩ", "Lid", "lid", "a/b", "..", "con", "screw (M3)"].map(String::from).into();
    let new = new_keys(old.iter());
    let keys: Vec<_> = old.iter().map(|k| new[k].as_str()).collect();
    assert_eq!(keys, ["Resistor 5 kΩ", "Resistor 5 kΩ 2", "Lid", "lid 2", "ab", "part", "part 2", "screw (M3)"]);
}

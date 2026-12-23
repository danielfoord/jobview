//! Changes to the list itself: its parts, what each works order takes, and the works orders.
//!
//! The page and the MCP server send the same ones. Each says in plain words what it did, for a preview and for the
//! history. A part goes by its key or its full name; a works order by its number, its key or its name. So one change can
//! name what another one before it added.

use super::*;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    AddPart(NewPart),
    ChangePart(PartChange),
    /// It is replaced by another, or not needed. Its purchases stay.
    RetirePart {
        part: String,
        replaced_by: Option<String>,
        /// How many of the new one take the place of one of the old. 1 if left out.
        each: Option<f64>,
    },
    /// Undoes only the retiring. What used the part doesn't use it again by itself.
    BringBackPart {
        part: String,
    },
    /// Only the parts that change. None of a part takes it out.
    SetOrderParts {
        order: String,
        parts: Vec<Need>,
    },
    AddOrder(NewOrder),
    ChangeOrder(OrderChange),
    RemoveOrder {
        order: String,
    },
    /// The user's own notes, all of them. Empty removes them.
    SetNotes {
        order: String,
        text: String,
    },
    AddModel {
        part: String,
        path: String,
    },
    ReplaceModel {
        part: String,
        model: Option<ModelRef>,
        path: String,
    },
    RemoveModel {
        part: String,
        model: Option<ModelRef>,
    },
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NewPart {
    pub name: String,
    /// Made by a works order, not bought.
    pub made: bool,
    pub category: String,
    pub mpn: String,
    pub unit: String,
    pub pack: Option<f64>,
    pub note: String,
    pub issue: Option<u32>,
    pub do_not_order_before: Option<String>,
    pub price: Option<f64>,
    pub shop: String,
    pub url: String,
    pub orders: Vec<Use>,
}

/// How many a works order takes, for all that it makes together.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Use {
    pub order: String,
    pub quantity: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub part: String,
    pub quantity: f64,
    /// False for a tool, or a roll that does for every order. As it was if left out.
    pub used_up: Option<bool>,
}

/// What is left out stays as it is.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PartChange {
    pub part: String,
    pub name: Option<String>,
    pub category: Option<String>,
    pub mpn: Option<String>,
    pub unit: Option<String>,
    pub pack: Option<f64>,
    pub note: Option<String>,
    #[serde(deserialize_with = "given")]
    pub issue: Option<Option<u32>>,
    #[serde(deserialize_with = "given")]
    pub do_not_order_before: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NewOrder {
    pub name: String,
    pub stage: String,
    /// The part it makes, if it makes one.
    pub makes: Option<String>,
    /// How many of it. 1 if left out.
    pub quantity: Option<f64>,
    pub issue: Option<u32>,
    pub hold: String,
    pub plan_note: String,
    pub file: String,
    pub after: Vec<String>,
    pub steps: Vec<String>,
    pub parts: Vec<Need>,
}

/// What is left out stays as it is.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OrderChange {
    pub order: String,
    pub name: Option<String>,
    pub stage: Option<String>,
    /// Its parts go up and down with it.
    pub quantity: Option<f64>,
    #[serde(deserialize_with = "given")]
    pub issue: Option<Option<u32>>,
    pub hold: Option<String>,
    pub plan_note: Option<String>,
    pub file: Option<String>,
    pub after: Option<Vec<String>>,
    pub steps: Option<Vec<String>>,
}

/// The id of a file the user added, or the path of one of the project's.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ModelRef {
    Id(i64),
    Name(String),
}

/// Tells null, which takes a value away, from nothing said.
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(from: D) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(from).map(Some)
}

// ------------------------------------------------------------------ finding what is meant

pub fn number(o: &OrderView) -> String {
    format!("WO-{:03}", o.number)
}

pub fn find_order<'a>(s: &'a State, asked: &str) -> Res<&'a OrderView> {
    let text = asked.trim().to_uppercase();
    let n: Option<i64> = text.strip_prefix("WO-").unwrap_or(&text).parse().ok();
    // As a list to choose from has it: `WO-012 Frame`.
    if let Some(o) = s.orders.iter().find(|o| o.title().to_uppercase() == text) {
        return Ok(o);
    }
    if let Some(o) = s.orders.iter().find(|o| o.order.key == asked || Some(o.number) == n) {
        return Ok(o);
    }
    let named: Vec<_> = s.orders.iter().filter(|o| o.order.name.to_uppercase() == text).collect();
    match named[..] {
        [o] => Ok(o),
        [] => Err(format!("There is no works order {asked}.")),
        _ => Err(format!("Several works orders are called {asked}: {}.", named.iter().map(|o| number(o)).collect::<Vec<_>>().join(", "))),
    }
}

/// Of the parts that `fits` lets through, which `kind` names.
pub fn find_part<'a>(s: &'a State, asked: &str, kind: &str, fits: impl Fn(&ItemView) -> bool) -> Res<&'a ItemView> {
    let low = asked.trim().to_lowercase();
    let all = || s.items.iter().filter(|i| fits(i));
    all().find(|i| i.item.key == asked).or_else(|| all().find(|i| i.item.name.to_lowercase() == low)).ok_or_else(|| {
        let near: Vec<_> = all().filter(|i| !low.is_empty() && i.item.name.to_lowercase().contains(&low)).take(8).map(|i| i.item.name.as_str()).collect();
        if near.is_empty() { format!("There is no {kind} {asked}.") } else { format!("Which one: {}?", near.join("; ")) }
    })
}

fn any_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    find_part(s, asked, "part", |_| true)
}

/// For something that is to use it from now on.
fn live_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    let i = any_part(s, asked)?;
    if i.item.retired { Err(format!("{} is retired. Bring it back first.", i.item.name)) } else { Ok(i) }
}

/// One whose parts and place in the order of work can still change.
fn open_order<'a>(s: &'a State, asked: &str) -> Res<&'a OrderView> {
    let o = find_order(s, asked)?;
    match o.status {
        Status::Started | Status::Done => Err(format!("{} has been started, and its parts are taken from stock. Put it back to not started first.", o.title())),
        _ => Ok(o),
    }
}

fn stage(s: &State, asked: &str) -> Res<String> {
    let found = s.stages.iter().find(|x| x.eq_ignore_ascii_case(asked.trim()));
    found.cloned().ok_or_else(|| format!("There is no stage “{asked}”. There are: {}.", s.stages.join(", ")))
}

fn orders_of(s: &State, asked: &[String]) -> Res<Vec<String>> {
    let mut keys = Vec::new();
    for a in asked {
        let key = &find_order(s, a)?.order.key;
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    Ok(keys)
}

// ------------------------------------------------------------------ checking what is given

fn filled(text: &str, what: &str) -> Res<String> {
    let text = text.trim();
    if text.is_empty() { Err(format!("{what} can't be empty.")) } else { Ok(text.into()) }
}

fn above_zero(v: f64, what: &str) -> Res<f64> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{what} must be more than 0.")) }
}

fn steps(given: &[String]) -> Res<Vec<String>> {
    let steps = given.iter().map(|s| filled(s, "A step")).collect::<Res<Vec<_>>>()?;
    if steps.is_empty() {
        return Err("A works order needs at least one step.".into());
    }
    if let Some(twice) = steps.iter().enumerate().find_map(|(n, s)| steps[..n].contains(s).then_some(s)) {
        return Err(format!("The step “{twice}” is there twice."));
    }
    Ok(steps)
}

/// As the others are written, if there is one like it.
fn category(s: &State, given: &str) -> Res<String> {
    let given = given.trim();
    let mut all: Vec<_> = s.items.iter().filter(|i| !i.item.made).map(|i| &i.item.category).collect();
    all.sort();
    all.dedup();
    if given.is_empty() {
        return Err(format!("What kind of part is it? There are: {}.", all.into_iter().cloned().collect::<Vec<_>>().join(", ")));
    }
    Ok(all.into_iter().find(|c| c.eq_ignore_ascii_case(given)).cloned().unwrap_or_else(|| given.into()))
}

/// `but`: the part that is to have the name.
fn free_name(s: &State, name: &str, but: &str) -> Res<String> {
    let name = filled(name, "The name")?;
    match s.items.iter().find(|i| i.item.key != but && i.item.name.to_lowercase() == name.to_lowercase()) {
        Some(i) if i.item.retired => Err(format!("{name} is there already, but retired. Bring it back instead.")),
        Some(_) => Err(format!("There is already a part called {name}.")),
        None => Ok(name),
    }
}

/// Of the user's own, so that no plan has the same. `taken` looks where one was ever used.
fn new_key(tx: &Transaction, name: &str, taken: &str) -> Res<String> {
    let mut slug = String::from("my");
    for word in name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(6) {
        slug = format!("{slug}-{word}");
    }
    for n in 1.. {
        let key = if n == 1 { slug.clone() } else { format!("{slug}-{n}") };
        if !tx.query_row(taken, [&key], |r| r.get::<_, bool>(0)).map_err(sql)? {
            return Ok(key);
        }
    }
    unreachable!()
}

// ------------------------------------------------------------------ the rows

/// As kept: in a [`State`] a part has the user's price already.
fn kept_part(tx: &Transaction, key: &str) -> Res<Item> {
    json(&tx.query_row("SELECT data FROM item WHERE key = ?1", [key], |r| r.get::<_, String>(0)).map_err(sql)?)
}

fn keep_part(tx: &Transaction, i: &Item) -> Res<()> {
    tx.execute("INSERT INTO item VALUES (?1, (SELECT max(0, coalesce(max(seq), 0) + 1) FROM item), ?2) ON CONFLICT (key) DO UPDATE SET data = ?2", params![i.key, encode(i)])
        .map_err(sql)?;
    Ok(())
}

fn kept_orders(tx: &Transaction) -> Res<Vec<Order>> {
    rows(tx, "SELECT data FROM works_order ORDER BY seq", |r| r.get::<_, String>(0))?.iter().map(|d| json(d)).collect()
}

fn keep_order(tx: &Transaction, o: &Order) -> Res<()> {
    tx.execute(
        "INSERT INTO works_order VALUES (?1, (SELECT max(0, coalesce(max(seq), 0) + 1) FROM works_order), 1, ?2) ON CONFLICT (key) DO UPDATE SET data = ?2",
        params![o.key, encode(o)],
    )
    .map_err(sql)?;
    tx.execute("INSERT INTO order_number (key) SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM order_number WHERE key = ?1)", [&o.key]).map_err(sql)?;
    Ok(())
}

/// Makes what goes into one `parent` agree with the works orders that make it: what they take together, for each.
fn settle(tx: &Transaction, parent: &str, child: &str) -> Res<()> {
    let makers: Vec<_> = kept_orders(tx)?.into_iter().filter(|o| o.item.as_deref() == Some(parent)).collect();
    let taken: f64 = makers.iter().filter_map(|o| o.parts.get(child)).sum();
    let mut each = if taken > 0.0 { taken / makers.iter().map(|o| o.qty).sum::<f64>() } else { 0.0 };
    // A roll that does for all of them is part of the thing. A tool isn't.
    if each == 0.0 && kept_part(tx, child)?.shared {
        each = makers.iter().filter_map(|o| o.needs.get(child)).copied().fold(0.0, f64::max);
    }
    if each > 0.0 {
        tx.execute("INSERT INTO line VALUES (?1, ?2, ?3) ON CONFLICT (parent, child) DO UPDATE SET qty = ?3", params![parent, child, each])
    } else {
        tx.execute("DELETE FROM line WHERE parent = ?1 AND child = ?2", [parent, child])
    }
    .map_err(sql)?;
    Ok(())
}

/// Sets how many an order takes. 0 takes the part out.
fn put(tx: &Transaction, order: &str, part: &Item, qty: f64, used_up: Option<bool>) -> Res<()> {
    if !(qty.is_finite() && qty >= 0.0) {
        return Err(format!("That isn't a quantity of {}.", part.name));
    }
    // One that was only kept because it was bought is on the list again.
    if qty > 0.0 {
        tx.execute("UPDATE item SET seq = (SELECT max(seq) + 1 FROM item) WHERE key = ?1 AND seq < 0", [&part.key]).map_err(sql)?;
    }
    let mut o = kept_orders(tx)?.into_iter().find(|o| o.key == order).ok_or("There is no such works order.")?;
    let was = if o.parts.contains_key(&part.key) { Some(true) } else { o.needs.contains_key(&part.key).then_some(false) };
    if qty == 0.0 && was.is_none() {
        return Err(format!("{} doesn't use {}.", o.name, part.name));
    }
    let used_up = used_up.or(was).unwrap_or(!part.shared);
    let (into, out_of) = if used_up { (&mut o.parts, &mut o.needs) } else { (&mut o.needs, &mut o.parts) };
    out_of.shift_remove(&part.key);
    if qty > 0.0 {
        into.insert(part.key.clone(), qty);
    } else {
        into.shift_remove(&part.key);
    }
    keep_order(tx, &o)?;
    match &o.item {
        Some(item) => settle(tx, item, &part.key),
        None => Ok(()),
    }
}

// ------------------------------------------------------------------ the changes

/// Says what it did.
pub(super) fn apply(tx: &Transaction, now: &State, edit: Edit, files: &mut Files) -> Res<String> {
    match edit {
        Edit::AddPart(new) => add_part(tx, now, new),
        Edit::ChangePart(change) => change_part(tx, now, change),
        Edit::RetirePart { part, replaced_by, each } => retire(tx, now, &part, replaced_by, each),
        Edit::BringBackPart { part } => {
            let i = any_part(now, &part)?;
            if !i.item.retired {
                return Err(format!("{} isn't retired.", i.item.name));
            }
            keep_part(tx, &Item { retired: false, replaced_by: None, ..kept_part(tx, &i.item.key)? })?;
            Ok(format!("{} is back on the list", i.item.name))
        }
        Edit::SetOrderParts { order, parts } => {
            let o = open_order(now, &order)?;
            if parts.is_empty() {
                return Err("Which parts?".into());
            }
            let said = set_parts(tx, now, &o.order, &parts)?;
            Ok(format!("{}: {said}", o.title()))
        }
        Edit::AddOrder(new) => add_order(tx, now, new),
        Edit::ChangeOrder(change) => change_order(tx, now, change),
        Edit::RemoveOrder { order } => {
            let o = open_order(now, &order)?;
            if let Some(made) = o.order.item.as_ref().and_then(|k| now.items.iter().find(|i| i.item.key == *k)).filter(|i| !i.item.retired)
                && !now.orders.iter().any(|x| x.order.key != o.order.key && x.order.item == o.order.item)
            {
                return Err(format!("{} is the only one that makes {}. Retire that part instead: the order goes with it.", number(o), made.item.name));
            }
            remove_order(tx, now, o)?;
            Ok(format!("{} is off the list", o.title()))
        }
        Edit::SetNotes { order, text } => {
            let o = find_order(now, &order)?;
            let text = text.trim();
            if text == o.my_note.trim() {
                return Err(format!("The notes on {} say that already.", number(o)));
            }
            set_note(tx, &o.order.key, text)?;
            Ok(format!("Notes on {} {}", o.title(), if text.is_empty() { "removed" } else { "changed" }))
        }
        Edit::AddModel { part, path } => {
            let i = any_part(now, &part)?;
            let name = files.add(tx, &i.item.key, &path)?;
            Ok(format!("{}: model file {name} added", i.item.name))
        }
        Edit::ReplaceModel { part, model, path } => {
            let i = any_part(now, &part)?;
            let old = drop_model(tx, i, model, files)?;
            let name = files.add(tx, &i.item.key, &path)?;
            Ok(format!("{}: model file {old} replaced by {name}", i.item.name))
        }
        Edit::RemoveModel { part, model } => {
            let i = any_part(now, &part)?;
            let old = drop_model(tx, i, model, files)?;
            Ok(format!("{}: model file {old} removed", i.item.name))
        }
    }
}

fn add_part(tx: &Transaction, now: &State, new: NewPart) -> Res<String> {
    let name = free_name(now, &new.name, "")?;
    if new.made && (new.pack.is_some() || new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty()) {
        return Err(format!("{name} is made, so it has no pack, price or shop."));
    }
    let gate = new.do_not_order_before.map(|o| find_order(now, &o).map(|o| o.order.key.clone())).transpose()?;
    let key = new_key(
        tx,
        &name,
        "SELECT ?1 IN (SELECT key FROM item UNION SELECT item FROM purchase UNION SELECT item FROM source UNION SELECT item FROM sourced UNION SELECT item FROM searched UNION SELECT item FROM model)",
    )?;
    let item = Item {
        key: key.clone(),
        name: name.clone(),
        made: new.made,
        // What is made is sorted by the stage it is made in.
        category: if new.made { stage(now, &new.category)? } else { category(now, &new.category)? },
        mpn: new.mpn.trim().into(),
        unit: new.unit.trim().into(),
        pack: above_zero(new.pack.unwrap_or(1.0), "The pack size")?,
        note: new.note.trim().into(),
        issue: new.issue,
        gate,
        ..Default::default()
    };
    keep_part(tx, &item)?;
    if new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty() {
        sources::save(tx, &key, &[], None, Quote { shop: new.shop, url: new.url, price: new.price, currency: POUNDS.into() }, false)?;
    }
    let mut uses = Vec::new();
    for u in &new.orders {
        let o = open_order(now, &u.order)?;
        put(tx, &o.order.key, &item, above_zero(u.quantity, "The quantity")?, None)?;
        uses.push(format!("{} takes {}", number(o), u.quantity));
    }
    Ok(format!("New part {name}{}", if uses.is_empty() { String::new() } else { format!(": {}", uses.join(", ")) }))
}

fn change_part(tx: &Transaction, now: &State, change: PartChange) -> Res<String> {
    let view = any_part(now, &change.part)?;
    let i = &view.item;
    let mut to = kept_part(tx, &i.key)?;
    let mut said = Vec::new();
    if let Some(name) = change.name {
        to.name = free_name(now, &name, &i.key)?;
        said.push(format!("now called {}", to.name));
    }
    if let Some(c) = change.category {
        to.category = if i.made { stage(now, &c)? } else { category(now, &c)? };
        said.push(format!("kind {}", to.category));
    }
    if let Some(mpn) = change.mpn {
        to.mpn = mpn.trim().into();
        said.push(format!("part number {}", or_none(&to.mpn)));
    }
    if let Some(unit) = change.unit {
        to.unit = unit.trim().into();
        said.push(format!("unit {}", or_none(&to.unit)));
    }
    if let Some(pack) = change.pack.filter(|p| *p != i.pack) {
        if i.made {
            return Err(format!("{} is made, so it has no pack.", i.name));
        }
        to.pack = above_zero(pack, "The pack size")?;
        said.push(format!("pack of {pack}, was {}", i.pack));
        // The price was for the other pack, and nobody knows what this one costs.
        if sources::forget_prices(tx, view)? {
            said.push("price unknown until you set the one for this pack".into());
        }
    }
    if let Some(text) = change.note {
        to.note = text.trim().into();
        said.push(if to.note.is_empty() { "note removed" } else { "note changed" }.into());
    }
    if let Some(issue) = change.issue {
        to.issue = issue;
        said.push(issue.map_or("no issue".into(), |n| format!("issue #{n}")));
    }
    if let Some(gate) = change.do_not_order_before {
        let o = gate.map(|g| find_order(now, &g)).transpose()?;
        to.gate = o.map(|o| o.order.key.clone());
        said.push(o.map_or("can be ordered at any time".into(), |o| format!("not to be ordered before {}", number(o))));
    }
    if to == kept_part(tx, &i.key)? {
        return Err(format!("Nothing would change about {}.", i.name));
    }
    keep_part(tx, &to)?;
    Ok(format!("{}: {}", i.name, said.join(", ")))
}

fn or_none(text: &str) -> &str {
    if text.is_empty() { "none" } else { text }
}

fn retire(tx: &Transaction, now: &State, part: &str, by: Option<String>, each: Option<f64>) -> Res<String> {
    let v = any_part(now, part)?;
    let (key, name) = (&v.item.key, &v.item.name);
    if v.item.retired {
        return Err(format!("{name} is retired already."));
    }
    if *key == now.root {
        return Err(format!("{name} is what the whole list is for."));
    }
    let by = by.map(|b| live_part(now, &b)).transpose()?;
    if by.is_some_and(|b| b.item.key == *key) {
        return Err(format!("{name} can't replace itself."));
    }
    if each.is_some() && by.is_none() {
        return Err("`each` is for a part that takes its place.".into());
    }
    let each = above_zero(each.unwrap_or(1.0), "How many take the place of one")?;
    let (mut uses, mut stay) = (Vec::new(), Vec::new());
    for o in now.orders.iter() {
        let Some(qty) = o.order.parts.get(key).or(o.order.needs.get(key)) else { continue };
        // What has been started took the old part, and keeps it.
        if matches!(o.status, Status::Started | Status::Done) {
            stay.push(number(o));
            continue;
        }
        if let Some(b) = by {
            let more = o.order.parts.get(&b.item.key).or(o.order.needs.get(&b.item.key)).copied().unwrap_or(0.0);
            put(tx, &o.order.key, &b.item, more + qty * each, Some(o.order.parts.contains_key(key)))?;
        }
        put(tx, &o.order.key, &v.item, 0.0, None)?;
        uses.push(number(o));
    }
    keep_part(tx, &Item { retired: true, replaced_by: by.map(|b| b.item.key.clone()), ..kept_part(tx, key)? })?;
    let mut said = match by {
        Some(b) if each != 1.0 => format!("{name} is replaced by {}, {each} for each", b.item.name),
        Some(b) => format!("{name} is replaced by {}", b.item.name),
        None => format!("{name} is not needed any more"),
    };
    if !uses.is_empty() {
        said += &format!(" in {}", uses.join(", "));
    }
    // Making it is no longer needed either.
    for o in now.orders.iter().filter(|o| o.order.item.as_ref() == Some(key) && !matches!(o.status, Status::Started | Status::Done)) {
        remove_order(tx, now, o)?;
        said += &format!("; {}, which makes it, is off the list", number(o));
    }
    if !stay.is_empty() {
        said += &format!("; {} took it already", stay.join(", "));
    }
    if v.bought > 0.0 {
        said += &format!("; what was bought of it stays recorded: {}", v.bought);
    }
    Ok(said)
}

fn set_parts(tx: &Transaction, now: &State, order: &Order, parts: &[Need]) -> Res<String> {
    let mut said = Vec::new();
    for n in parts {
        let i = if n.quantity == 0.0 { any_part(now, &n.part)? } else { live_part(now, &n.part)? };
        if order.item.as_ref() == Some(&i.item.key) {
            return Err(format!("{} can't be a part of itself.", i.item.name));
        }
        put(tx, &order.key, &i.item, n.quantity, n.used_up)?;
        let was = order.parts.get(&i.item.key).or(order.needs.get(&i.item.key));
        said.push(match was {
            _ if n.quantity == 0.0 => format!("no {}", i.item.name),
            Some(was) if *was != n.quantity => format!("{} × {}, was {was}", n.quantity, i.item.name),
            _ => format!("{} × {}", n.quantity, i.item.name),
        });
    }
    Ok(said.join("; "))
}

fn add_order(tx: &Transaction, now: &State, new: NewOrder) -> Res<String> {
    let name = filled(&new.name, "The name")?;
    if let Some(o) = now.orders.iter().find(|o| o.order.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} is already called {name}.", number(o)));
    }
    let made = new.makes.map(|m| live_part(now, &m)).transpose()?;
    if let Some(i) = made.filter(|i| !i.item.made) {
        return Err(format!("{} is bought, not made.", i.item.name));
    }
    if new.quantity.is_some() && made.is_none() {
        return Err("A quantity is for an order that makes something. Say what with `makes`.".into());
    }
    let order = Order {
        key: new_key(tx, &name, "SELECT ?1 IN (SELECT key FROM works_order UNION SELECT key FROM order_number)")?,
        item: made.map(|i| i.item.key.clone()),
        qty: above_zero(new.quantity.unwrap_or(1.0), "The quantity")?,
        name: name.clone(),
        stage: stage(now, &new.stage)?,
        issue: new.issue,
        hold: new.hold.trim().into(),
        note: new.plan_note.trim().into(),
        source: new.file.trim().into(),
        after: orders_of(now, &new.after)?,
        steps: steps(&new.steps)?,
        ..Default::default()
    };
    keep_order(tx, &order)?;
    let n: i64 = tx.query_row("SELECT number FROM order_number WHERE key = ?1", [&order.key], |r| r.get(0)).map_err(sql)?;
    let mut said = format!("New works order WO-{n:03} {name}, in {}", order.stage);
    if let Some(i) = made {
        said += &format!(", makes {} × {}", order.qty, i.item.name);
    }
    if !new.parts.is_empty() {
        said += &format!("; {}", set_parts(tx, now, &order, &new.parts)?);
    }
    Ok(said)
}

fn change_order(tx: &Transaction, now: &State, change: OrderChange) -> Res<String> {
    let o = find_order(now, &change.order)?;
    if change.hold.is_some() || change.after.is_some() || change.quantity.is_some() {
        open_order(now, &change.order)?;
    }
    let mut to = o.order.clone();
    let mut said = Vec::new();
    if let Some(name) = change.name {
        to.name = filled(&name, "The name")?;
        if let Some(x) = now.orders.iter().find(|x| x.order.key != to.key && x.order.name.to_lowercase() == to.name.to_lowercase()) {
            return Err(format!("{} is already called {}.", number(x), to.name));
        }
        said.push(format!("now called {}", to.name));
    }
    if let Some(s) = change.stage {
        to.stage = stage(now, &s)?;
        said.push(format!("in {}", to.stage));
    }
    if let Some(issue) = change.issue {
        to.issue = issue;
        said.push(issue.map_or("no issue".into(), |n| format!("issue #{n}")));
    }
    if let Some(hold) = change.hold {
        to.hold = hold.trim().into();
        said.push(if to.hold.is_empty() { "nothing holds it up any more".into() } else { format!("held up: {}", to.hold) });
    }
    if let Some(text) = change.plan_note {
        to.note = text.trim().into();
        said.push(if to.note.is_empty() { "note at its top removed" } else { "note at its top changed" }.into());
    }
    if let Some(file) = change.file {
        to.source = file.trim().into();
        said.push(format!("file {}", or_none(&to.source)));
    }
    if let Some(after) = change.after {
        to.after = orders_of(now, &after)?;
        let names: Vec<_> = to.after.iter().filter_map(|k| now.orders.iter().find(|o| o.order.key == *k)).map(number).collect();
        said.push(if names.is_empty() { "waits for no other order".into() } else { format!("waits for {}", names.join(", ")) });
    }
    if let Some(given) = change.steps {
        if o.status == Status::Done {
            return Err(format!("{} is done. Put it back to not started to change its steps.", number(o)));
        }
        to.steps = steps(&given)?;
        let lost: Vec<_> = o.order.steps.iter().zip(&o.ticked).filter(|(s, ticked)| **ticked && !to.steps.contains(s)).map(|(s, _)| s).collect();
        for step in &lost {
            tx.execute("DELETE FROM step_done WHERE key = ?1 AND step = ?2", [&to.key, *step]).map_err(sql)?;
        }
        said.push(match lost.len() {
            0 => format!("{} steps", to.steps.len()),
            n => format!("{} steps; {n} that was ticked is gone or worded differently, so that tick is gone", to.steps.len()),
        });
    }
    if let Some(qty) = change.quantity.filter(|q| *q != to.qty) {
        if to.item.is_none() {
            return Err(format!("{} makes nothing, so it has no quantity.", number(o)));
        }
        let times = above_zero(qty, "The quantity")? / to.qty;
        to.parts.values_mut().for_each(|q| *q *= times);
        said.push(format!("makes {qty}, was {}, and takes parts for that many", to.qty));
        to.qty = qty;
    }
    if to == o.order {
        return Err(format!("Nothing would change about {}.", o.title()));
    }
    keep_order(tx, &to)?;
    if let Some(item) = to.item.as_ref().filter(|_| to.qty != o.order.qty) {
        for l in now.lines.iter().filter(|l| l.parent == *item) {
            settle(tx, item, &l.child)?;
        }
    }
    Ok(format!("{}: {}", o.title(), said.join(", ")))
}

/// Its number is never used again, and its notes stay in the database.
fn remove_order(tx: &Transaction, now: &State, o: &OrderView) -> Res<()> {
    let key = &o.order.key;
    // As it is now: retiring a part has changed some already.
    if let Some(x) = kept_orders(tx)?.into_iter().find(|x| x.after.contains(key)) {
        let x = find_order(now, &x.key)?;
        return Err(format!("{} waits for {}. Change that first.", x.title(), number(o)));
    }
    if let Some(i) = now.items.iter().find(|i| i.item.gate.as_ref() == Some(key) && !i.item.retired) {
        return Err(format!("{} isn't to be ordered before {}. Change that first.", i.item.name, number(o)));
    }
    tx.execute("DELETE FROM works_order WHERE key = ?1", [key]).map_err(sql)?;
    if let Some(item) = &o.order.item {
        for l in now.lines.iter().filter(|l| l.parent == *item) {
            settle(tx, item, &l.child)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ model files

/// What is to happen to the copies of the user's model files, once the database has agreed.
pub(super) struct Files<'a> {
    pub dir: Option<&'a Path>,
    copies: Vec<(PathBuf, PathBuf)>,
    old: Vec<PathBuf>,
}

/// Copies just made. Gone again unless they are kept.
pub(super) struct Copies(Vec<PathBuf>);

impl Drop for Copies {
    fn drop(&mut self) {
        for file in &self.0 {
            let _ = std::fs::remove_file(file);
        }
    }
}

impl<'a> Files<'a> {
    pub fn new(dir: Option<&'a Path>) -> Self {
        Self { dir, copies: vec![], old: vec![] }
    }

    /// Notes a file for a part. Gives its name.
    pub fn add(&mut self, tx: &Transaction, item: &str, path: &str) -> Res<String> {
        let dir = self.dir.ok_or("Model files can't be kept without a database file.")?;
        let from = Path::new(path);
        let (Some(name), Some(extension)) = (from.file_name(), from.extension()) else { return Err("That isn't a file.".into()) };
        if !from.is_absolute() {
            return Err(format!("Give the whole path of {path}, from the root of the disk."));
        }
        if !stepview_loader::is_model(from) {
            return Err("Only STEP, STL, OBJ and 3MF files can be shown.".into());
        }
        // Now, so that a preview finds out too.
        let there = std::fs::File::open(from).and_then(|f| f.metadata()).map_err(|e| format!("Can't read {path}: {e}"))?;
        if !there.is_file() {
            return Err(format!("{path} isn't a file."));
        }
        let (name, extension) = (name.to_string_lossy().into_owned(), extension.to_string_lossy().to_ascii_lowercase());
        tx.execute("INSERT INTO model (item, name, extension, added_on) VALUES (?1, ?2, ?3, date('now', 'localtime'))", [item, &name, &extension]).map_err(sql)?;
        self.copies.push((from.into(), dir.join(format!("{}.{extension}", tx.last_insert_rowid()))));
        Ok(name)
    }

    pub fn remove(&mut self, tx: &Transaction, id: i64) -> Res<()> {
        let extension: Option<String> = tx.query_row("DELETE FROM model WHERE id = ?1 RETURNING extension", [id], |r| r.get(0)).optional().map_err(sql)?;
        let file = format!("{id}.{}", extension.ok_or("There is no such model file.")?);
        // One added in the same go was never copied.
        self.copies.retain(|(_, to)| !to.ends_with(&file));
        self.old.extend(self.dir.map(|d| d.join(&file)));
        Ok(())
    }

    pub fn copy(&self) -> Res<Copies> {
        let mut made = Copies(vec![]);
        for (from, to) in &self.copies {
            made.0.push(to.clone());
            std::fs::create_dir_all(to.parent().expect("in a folder")).and_then(|()| std::fs::copy(from, to)).map_err(|e| format!("Can't copy {}: {e}", from.display()))?;
        }
        Ok(made)
    }

    /// Once the change is in the database: the list must never name a copy that is gone.
    pub fn done(self, mut made: Copies) {
        made.0.clear();
        for file in self.old {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Takes a model off a part, whether the user added it or the project has it. Gives its name.
fn drop_model(tx: &Transaction, i: &ItemView, which: Option<ModelRef>, files: &mut Files) -> Res<String> {
    let name = &i.item.name;
    let m = match (which, &i.models[..]) {
        (_, []) => return Err(format!("{name} has no model file.")),
        (None, [only]) => only,
        (None, all) => return Err(format!("Which model file of {name}: {}?", all.iter().map(called).collect::<Vec<_>>().join("; "))),
        (Some(ModelRef::Id(id)), all) => all.iter().find(|m| m.id == Some(id)).ok_or_else(|| format!("{name} has no model file with the id {id}."))?,
        (Some(ModelRef::Name(n)), all) => {
            let named: Vec<_> = all.iter().filter(|m| m.name == n).collect();
            match named[..] {
                [] => return Err(format!("{name} has no model file {n}.")),
                [m, ..] if m.id.is_none() => m,
                [m] => m,
                _ => return Err(format!("Which one: {}?", named.iter().map(|m| called(m)).collect::<Vec<_>>().join("; "))),
            }
        }
    };
    match m.id {
        Some(id) => files.remove(tx, id)?,
        None => {
            let mut item = kept_part(tx, &i.item.key)?;
            item.models.retain(|x| x.file != m.name || x.parts != m.parts);
            keep_part(tx, &item)?;
        }
    }
    Ok(m.name.clone())
}

fn called(m: &ModelView) -> String {
    m.id.map_or_else(|| m.name.clone(), |id| format!("{id} ({})", m.name))
}

// ------------------------------------------------------------------ all of them together

/// One after the other, each on what the one before it left. Says what each did.
pub(super) fn apply_all(tx: &Transaction, now: &State, edits: Vec<Edit>, files: &mut Files) -> Res<Vec<String>> {
    if edits.is_empty() {
        return Err("What is to change?".into());
    }
    let of = edits.len();
    let mut says = Vec::new();
    let mut later: Option<State> = None;
    for (n, edit) in edits.into_iter().enumerate() {
        says.push(apply(tx, later.as_ref().unwrap_or(now), edit, files).map_err(|e| if of == 1 { e } else { format!("Change {} of {of}: {e}", n + 1) })?);
        if n + 1 < of {
            later = Some(state(tx, files.dir, None)?);
        }
    }
    Ok(says)
}

/// Refuses a list in which works orders wait for each other or something is missing, if it wasn't so before.
/// Otherwise gives what the changes bring that is worth a second look.
pub(super) fn judge(before: &State, after: &State) -> Res<Vec<String>> {
    // Missing model files are looked for on the disk, so they are no fault of the change.
    let faults = |s: &State| s.problems.iter().filter(|p| p.todo == CORRECT_IT && !p.short).map(|p| p.text.clone()).collect::<Vec<_>>();
    let (was, is) = (faults(before), faults(after));
    // By number: one that was there reads differently once a name in it has changed.
    if is.len() > was.len() {
        return Err(is.into_iter().filter(|p| !was.contains(p)).collect::<Vec<_>>().join(" "));
    }
    let was = doubts(before);
    Ok(doubts(after).into_iter().filter(|d| !was.contains(d)).collect())
}

fn doubts(s: &State) -> Vec<String> {
    let mut all: Vec<_> = s.problems.iter().filter(|p| p.short).map(|p| p.text.clone()).collect();
    for i in s.items.iter().filter(|i| !i.item.retired && !i.dropped && i.item.key != s.root) {
        let name = &i.item.name;
        let made: f64 = s.orders.iter().filter(|o| o.order.item.as_ref() == Some(&i.item.key)).map(|o| o.order.qty).sum();
        if !i.item.made && i.needed == 0.0 {
            all.push(format!("No works order takes {name}, so it isn't on the buying list."));
        } else if i.item.made && made == 0.0 {
            all.push(format!("No works order makes {name}."));
        } else if i.item.made && !i.item.trial && made > i.needed + NEAR {
            all.push(format!("The works orders make {made} of {name}, but {} are needed.", i.needed));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::tests::{folder, plan, store};
    use super::*;

    /// As the page and the MCP server send them.
    fn edits(what: Value) -> Change {
        serde_json::from_value(json!({ "do": "edit", "edits": what })).unwrap()
    }

    fn done(s: &mut Store, what: Value) -> Done {
        s.make(edits(what), false).unwrap()
    }

    fn refused(s: &mut Store, what: Value) -> String {
        s.make(edits(what), false).unwrap_err()
    }

    fn part<'a>(s: &'a State, name: &str) -> &'a ItemView {
        any_part(s, name).unwrap()
    }

    fn order<'a>(s: &'a State, name: &str) -> &'a OrderView {
        find_order(s, name).unwrap()
    }

    fn line(s: &State, parent: &str, child: &str) -> Option<f64> {
        let key = |n: &str| &part(s, n).item.key;
        s.lines.iter().find(|l| l.parent == *key(parent) && l.child == *key(child)).map(|l| l.qty)
    }

    fn buy(s: &mut Store, item: &str, packs: f64) {
        let lines = vec![Bought { item: item.into(), packs, paid: Some(2.0), supplier: String::new() }];
        s.change(Change::Buy { lines, date: "2027-01-05".into(), arrived: true }).unwrap();
    }

    fn rows_now(s: &Store) -> Rows {
        all_rows(s.db()).unwrap()
    }

    #[test]
    fn a_part_is_added_to_an_order_and_changed() {
        let mut s = store(&plan());
        let new = json!([{ "do": "add_part", "name": "Hinge", "category": "things", "pack": 2, "price": 3.0, "shop": "Shop", "orders": [{ "order": "WO-001", "quantity": 4 }] }]);
        let d = done(&mut s, new.clone());
        assert_eq!(d.says, ["New part Hinge: WO-001 takes 4"]);
        let i = part(&d.state, "Hinge");
        assert_eq!((i.item.key.as_str(), i.item.category.as_str(), i.needed, i.packs_to_buy, i.item.price), ("my-hinge", "Things", 4.0, 2.0, Some(3.0)));
        assert_eq!(line(&d.state, "Box", "Hinge"), Some(2.0), "what goes into one box agrees with the order for two");
        assert!(refused(&mut s, new).contains("already a part called Hinge"));

        let d = done(&mut s, json!([{ "do": "change_part", "part": "hinge", "name": "Hinge, 20 mm", "note": "Brass", "issue": 7, "pack": 10 }]));
        let i = part(&d.state, "my-hinge");
        assert_eq!((i.item.name.as_str(), i.item.note.as_str(), i.item.issue, i.packs_to_buy), ("Hinge, 20 mm", "Brass", Some(7), 1.0));
        assert_eq!((i.item.price, i.item.supplier.as_str()), (None, "Shop"), "the price was for another pack");
        let d = done(
            &mut s,
            json!([{ "do": "add_order", "name": "Ask", "stage": "Work", "steps": ["Ask."] }, { "do": "change_part", "part": "my-hinge", "issue": null, "do_not_order_before": "WO-003 Ask" }]),
        );
        assert_eq!((d.state.problems.len(), part(&d.state, "my-hinge").item.issue), (0, None));
        assert!(!part(&d.state, "my-hinge").released);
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
        assert!(i.item.retired && i.packs_to_buy == 0.0 && i.needed == 0.0 && i.bought == 1.0);
        assert!((before.money.to_spend - d.state.money.to_spend - 0.1).abs() < 1e-9);
        assert_eq!((d.state.money.spent, d.state.purchases.len()), (2.0, 1));
        assert_eq!(line(&d.state, "Box", "Lid"), None);
        assert!(d.says[0].contains("not needed any more in WO-001") && d.says[0].contains("stays recorded: 1"), "{:?}", d.says);
        assert!(d.doubts.is_empty(), "{:?}", d.doubts);
        assert!(refused(&mut s, json!([{ "do": "set_order_parts", "order": "WO-001", "parts": [{ "part": "Lid", "quantity": 1 }] }])).contains("retired"));
        let d = done(&mut s, json!([{ "do": "bring_back_part", "part": "Lid" }]));
        assert!(!part(&d.state, "Lid").item.retired);
        assert_eq!(d.doubts, ["No works order takes Lid, so it isn't on the buying list."]);
    }

    #[test]
    fn a_part_takes_the_place_of_another() {
        let mut s = store(&plan());
        let d = done(&mut s, json!([{ "do": "add_part", "name": "Clip", "category": "Things" }, { "do": "retire_part", "part": "Lid", "replaced_by": "Clip", "each": 3 }]));
        let o = &order(&d.state, "WO-001").order;
        assert_eq!((o.parts.get("my-clip"), o.parts.get("lid")), (Some(&6.0), None));
        assert_eq!((line(&d.state, "Box", "Clip"), part(&d.state, "Lid").item.replaced_by.as_deref()), (Some(3.0), Some("my-clip")));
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
        for (item, packs) in [("screw", 9.0), ("lid", 2.0), ("glue", 1.0)] {
            buy(&mut s, item, packs);
        }
        s.change(Change::Start { order: "box".into() }).unwrap();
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
        let now = s.change(Change::Reopen { order: "box".into() }).unwrap();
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
        assert_eq!((o.order.stage.as_str(), &o.order.after[..], o.order.parts["glue"], o.status), ("Work", &["crate".to_string()][..], 1.0, Status::Waiting));
        let d = done(
            &mut s,
            json!([{ "do": "change_order", "order": "Paint it", "name": "Paint the crate", "issue": 3, "hold": "No colour yet", "file": "paint.md", "plan_note": "Outside", "after": [], "steps": ["Sand it.", "Paint it twice."] }]),
        );
        let o = &order(&d.state, "WO-003").order;
        assert_eq!(
            (o.name.as_str(), o.issue, o.hold.as_str(), o.source.as_str(), o.note.as_str(), o.after.len(), o.steps.len()),
            ("Paint the crate", Some(3), "No colour yet", "paint.md", "Outside", 0, 2)
        );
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
        s.change(Change::Start { order: "my-look".into() }).unwrap();
        for step in ["One", "Two"] {
            s.change(Change::Step { order: "my-look".into(), step: step.into(), done: true }).unwrap();
        }
        let d = done(&mut s, json!([{ "do": "change_order", "order": "Look", "steps": ["Zero", "Two", "One, well"] }]));
        assert_eq!(order(&d.state, "Look").ticked, [false, true, false]);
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
    fn notes_are_replaced_and_removed() {
        let mut s = store(&plan());
        s.change(Change::Note { order: "box".into(), text: "Don't buy the lids".into() }).unwrap();
        let d = done(&mut s, json!([{ "do": "set_notes", "order": "WO-001", "text": "Buy the lids" }]));
        assert_eq!(order(&d.state, "WO-001").my_note, "Buy the lids");
        assert_eq!(order(&done(&mut s, json!([{ "do": "set_notes", "order": "WO-001", "text": "" }])).state, "WO-001").my_note, "");
        done(&mut s, json!([{ "do": "change_part", "part": "Lid", "note": "Old" }]));
        assert_eq!(part(&done(&mut s, json!([{ "do": "change_part", "part": "Lid", "note": "" }])).state, "Lid").item.note, "");
    }

    #[test]
    fn a_preview_changes_nothing_and_one_bad_change_stops_all() {
        let mut s = store(&plan());
        let before = rows_now(&s);
        let good = json!({ "do": "retire_part", "part": "Lid" });
        let d = s.make(edits(json!([good, { "do": "add_part", "name": "Clip", "category": "Things" }])), true).unwrap();
        assert_eq!((d.says.len(), part(&d.state, "Lid").item.retired), (2, true));
        assert_eq!(rows_now(&s), before);
        let e = refused(&mut s, json!([good, { "do": "retire_part", "part": "Lidd" }]));
        assert_eq!(e, "Change 2 of 2: There is no part Lidd.");
        assert!(refused(&mut s, json!([])).contains("What is to change?"));
        assert_eq!(rows_now(&s), before);
        assert!(s.history().unwrap().is_empty());
        // For real it is one entry, and undone as one.
        done(&mut s, json!([good, { "do": "add_part", "name": "Clip", "category": "Things" }]));
        let all = s.history().unwrap();
        assert_eq!((all.len(), all[0].what.as_str()), (1, "Lid is not needed any more in WO-001; New part Clip"));
        s.change(Change::Restore { before: all[0].id }).unwrap();
        let back = rows_now(&s);
        assert!(before.keys().chain(back.keys()).all(|k| same(k, before.get(k), back.get(k))));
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
        let kept = || std::fs::read_dir(dir.join("test.models")).map_or(0, |d| d.count());
        let mut p = plan();
        p.items[0].models = vec![crate::plan::Model { file: "screw.step".into(), parts: vec![] }];
        let mut s = Store::open(&dir.join("test.db")).unwrap();
        s.load(&p).unwrap();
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
        assert_eq!((part(&d.state, "Lid").models.len(), kept()), (0, 0));
        // One of the project's own is only taken off the list.
        let d = done(&mut s, json!([{ "do": "replace_model", "part": "Screw", "model": "screw.step", "path": a }]));
        assert_eq!(part(&d.state, "Screw").models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["a.stl"]);
        assert!(refused(&mut s, json!([{ "do": "remove_model", "part": "Screw", "model": "screw.step" }])).contains("no model file"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_window_that_is_open_sees_what_another_program_changed_on_every_screen() {
        let dir = folder("two");
        let file = dir.join("test.db");
        let mut window = Store::open(&file).unwrap();
        window.load(&plan()).unwrap();
        let mut other = Store::open(&file).unwrap();
        // The app looks at this every second, and loads the list again once it is another.
        let version = window.version().unwrap();
        other.make(edits(json!([{ "do": "retire_part", "part": "Lid" }])), true).unwrap();
        assert_eq!(window.version().unwrap(), version, "a preview is no change");
        let new = json!([{ "do": "add_part", "name": "Clip", "category": "Things" }, { "do": "retire_part", "part": "Lid", "replaced_by": "Clip" }]);
        done(&mut other, new);
        assert_ne!(window.version().unwrap(), version);
        let now = window.state().unwrap();
        assert!(export(&now, "bom").unwrap().contains("Clip") && !export(&now, "bom").unwrap().contains("Lid"));
        assert!(export(&now, "buying").unwrap().contains("Clip") && export(&now, "orders").unwrap().contains("Clip"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_changes_outlive_a_newer_built_in_plan() {
        let mut s = store(&plan());
        done(
            &mut s,
            json!([
                { "do": "add_part", "name": "Clip", "category": "Things", "pack": 5 },
                { "do": "retire_part", "part": "Lid", "replaced_by": "Clip" },
                { "do": "change_part", "part": "Glue", "note": "The slow one" },
                { "do": "add_order", "name": "Paint it", "stage": "Work", "after": ["WO-002"], "steps": ["Paint it."] },
            ]),
        );
        let before = s.state().unwrap();
        // The new plan changes the same parts and order, and one that the user left alone.
        let mut new = plan();
        new.commit = "two".into();
        for i in &mut new.items {
            i.note = "From the plan".into();
        }
        new.lines.iter_mut().filter(|l| l.child == "lid").for_each(|l| l.qty = 2.0);
        new.orders[0].parts.insert("lid".into(), 4.0);
        s.load(&new).unwrap();
        assert!(s.state().unwrap().offer.is_some_and(|o| o.differs.iter().any(|d| d.kept)));
        let after = s.change(Change::Plan { take: true }).unwrap();
        assert_eq!(part(&after, "Screw").item.note, "From the plan");
        let same = |of: fn(&State) -> String| assert_eq!(of(&before), of(&after));
        same(|s| format!("{:?}", part(s, "Lid").item));
        same(|s| format!("{:?}", part(s, "Clip").item));
        same(|s| format!("{:?}", part(s, "Glue").item));
        same(|s| format!("{:?}", order(s, "WO-001").order));
        same(|s| format!("{:?}", order(s, "Paint it").order));
        assert_eq!((line(&after, "Box", "Lid"), line(&after, "Box", "Clip"), part(&after, "Lid").packs_to_buy), (None, Some(1.0), 0.0));
        assert!(after.problems.is_empty() && after.offer.is_none(), "{:?}", after.problems);
    }
}

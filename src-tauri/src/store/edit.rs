//! Changes to the list itself: its parts, what each works order takes, and the works orders.
//!
//! The page and the MCP server send the same ones. Each says in plain words what it did, for a preview.
//! A part goes by its key or its full name; a works order by its number, its key or its name. So one change can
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
    SetComments(Comments),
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
    /// Of filament.
    pub material: String,
    pub bare_board: bool,
    /// Markdown.
    pub comments: String,
    pub do_not_order_before: Option<String>,
    pub price: Option<f64>,
    pub shop: String,
    pub url: String,
    pub orders: Vec<Use>,
}

/// The comments on a works order or a part, in Markdown. All of them: empty removes them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Comments {
    pub order: Option<String>,
    pub part: Option<String>,
    pub text: String,
    /// Puts the text under what is there.
    pub add: bool,
    /// What they were when the writer began. Refused if somebody else has changed them since.
    pub was: Option<String>,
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
    pub material: Option<String>,
    pub bare_board: Option<bool>,
    #[serde(deserialize_with = "given")]
    pub do_not_order_before: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NewOrder {
    pub name: String,
    pub stage: String,
    pub kind: Option<Kind>,
    /// The part it makes, if it makes one.
    pub makes: Option<String>,
    /// How many of it. 1 if left out.
    pub quantity: Option<f64>,
    pub hold: String,
    /// Markdown.
    pub comments: String,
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
    /// None of them for null.
    #[serde(deserialize_with = "given")]
    pub kind: Option<Option<Kind>>,
    /// Its parts go up and down with it.
    pub quantity: Option<f64>,
    pub hold: Option<String>,
    pub file: Option<String>,
    pub after: Option<Vec<String>>,
    pub steps: Option<Vec<String>>,
}

/// The id of a file in the project, or the path of one of the design's.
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
    o.order.key.clone()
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

pub(super) fn any_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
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

pub(super) fn filled(text: &str, what: &str) -> Res<String> {
    let text = text.trim();
    if text.is_empty() { Err(format!("{what} can't be empty.")) } else { Ok(text.into()) }
}

fn above_zero(v: f64, what: &str) -> Res<f64> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{what} must be more than 0.")) }
}

/// Those that stay keep their ticks.
fn steps(given: &[String], old: &[Step]) -> Res<Vec<Step>> {
    let steps = given.iter().map(|s| filled(s, "A step")).collect::<Res<Vec<_>>>()?;
    if steps.is_empty() {
        return Err("A works order needs at least one step.".into());
    }
    if let Some(twice) = steps.iter().enumerate().find_map(|(n, s)| steps[..n].contains(s).then_some(s)) {
        return Err(format!("The step “{twice}” is there twice."));
    }
    Ok(steps.into_iter().map(|text| Step { done: old.iter().any(|s| s.done && s.text == text), text }).collect())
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

fn text(comments: &str) -> String {
    comments.replace("\r\n", "\n").trim_end().into()
}

// ------------------------------------------------------------------ the project

pub(super) fn part_mut<'a>(p: &'a mut Project, key: &str) -> Res<&'a mut Part> {
    p.parts.iter_mut().find(|i| i.key == key).ok_or_else(|| "There is no such part.".into())
}

pub(super) fn order_mut<'a>(p: &'a mut Project, key: &str) -> Res<&'a mut Order> {
    p.orders.iter_mut().find(|o| o.key == key).ok_or_else(|| "There is no such works order.".into())
}

/// Sets how many an order takes. 0 takes the part out.
fn put(p: &mut Project, order: &str, part: &Part, qty: f64, used_up: Option<bool>) -> Res<()> {
    if !(qty.is_finite() && qty >= 0.0) {
        return Err(format!("That isn't a quantity of {}.", part.name));
    }
    let o = order_mut(p, order)?;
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
    Ok(())
}

// ------------------------------------------------------------------ the changes

/// Says what it did.
fn apply(p: &mut Project, now: &State, edit: Edit) -> Res<String> {
    match edit {
        Edit::AddPart(new) => add_part(p, now, new),
        Edit::ChangePart(change) => change_part(p, now, change),
        Edit::RetirePart { part, replaced_by, each } => retire(p, now, &part, replaced_by, each),
        Edit::BringBackPart { part } => {
            let i = any_part(now, &part)?;
            if !i.item.retired {
                return Err(format!("{} isn't retired.", i.item.name));
            }
            let part = part_mut(p, &i.item.key)?;
            (part.retired, part.replaced_by) = (false, None);
            Ok(format!("{} is back on the list", i.item.name))
        }
        Edit::SetOrderParts { order, parts } => {
            let o = open_order(now, &order)?;
            if parts.is_empty() {
                return Err("Which parts?".into());
            }
            let said = set_parts(p, now, &o.order, &parts)?;
            Ok(format!("{}: {said}", o.title()))
        }
        Edit::AddOrder(new) => add_order(p, now, new),
        Edit::ChangeOrder(change) => change_order(p, now, change),
        Edit::RemoveOrder { order } => {
            let o = open_order(now, &order)?;
            if let Some(made) = o.order.item.as_ref().and_then(|k| now.items.iter().find(|i| i.item.key == *k)).filter(|i| !i.item.retired)
                && !now.orders.iter().any(|x| x.order.key != o.order.key && x.order.item == o.order.item)
            {
                return Err(format!("{} is the only one that makes {}. Retire that part instead: the order goes with it.", number(o), made.item.name));
            }
            remove_order(p, now, o)?;
            Ok(format!("{} is off the list", o.title()))
        }
        Edit::SetComments(c) => comment(p, now, c),
        Edit::AddModel { part, path } => {
            let i = any_part(now, &part)?;
            let name = add_model(p, i, &path)?;
            Ok(format!("{}: model file {name} added", i.item.name))
        }
        Edit::ReplaceModel { part, model, path } => {
            let i = any_part(now, &part)?;
            let old = drop_model(p, i, model)?;
            let name = add_model(p, i, &path)?;
            Ok(format!("{}: model file {old} replaced by {name}", i.item.name))
        }
        Edit::RemoveModel { part, model } => {
            let i = any_part(now, &part)?;
            let old = drop_model(p, i, model)?;
            Ok(format!("{}: model file {old} removed", i.item.name))
        }
    }
}

/// All of the comments, or what is to go under them.
fn comment(p: &mut Project, now: &State, c: Comments) -> Res<String> {
    let (title, comments) = match (&c.order, &c.part) {
        (Some(order), None) => {
            let o = find_order(now, order)?;
            (o.title(), &mut order_mut(p, &o.order.key)?.comments)
        }
        (None, Some(part)) => {
            let i = any_part(now, part)?;
            (i.item.name.clone(), &mut part_mut(p, &i.item.key)?.comments)
        }
        _ => return Err("Comments are on a works order or on a part: name one of them.".into()),
    };
    if c.was.is_some_and(|was| text(&was) != *comments) {
        return Err(format!("The comments on {title} were changed meanwhile. Copy what you wrote, and look at them again."));
    }
    let new = text(&c.text);
    if c.add && new.is_empty() {
        return Err("What is to be added?".into());
    }
    let new = if c.add && !comments.is_empty() { format!("{comments}\n\n{new}") } else { new };
    if new == *comments {
        return Err(format!("The comments on {title} say that already."));
    }
    *comments = new;
    let what = if c.add {
        "added to"
    } else if comments.is_empty() {
        "removed"
    } else {
        "changed"
    };
    Ok(format!("Comments on {title} {what}"))
}

fn add_part(p: &mut Project, now: &State, new: NewPart) -> Res<String> {
    let name = free_name(now, &new.name, "")?;
    if new.made && (new.pack.is_some() || new.bare_board || !new.material.is_empty() || new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty()) {
        return Err(format!("{name} is made, so it has no pack, material, price or shop."));
    }
    let gate = new.do_not_order_before.map(|o| find_order(now, &o).map(|o| o.order.key.clone())).transpose()?;
    // Not one that was ever used, or it would come with another part's purchases.
    let taken = p.parts.iter().map(|i| &i.key).chain(p.purchases.iter().map(|b| &b.item)).chain(p.models.keys()).map(|k| k.to_lowercase()).collect();
    let mut item = Part {
        key: project::new_key(&name, &taken),
        name: name.clone(),
        made: new.made,
        // What is made is sorted by the stage it is made in.
        category: if new.made { stage(now, &new.category)? } else { category(now, &new.category)? },
        mpn: new.mpn.trim().into(),
        unit: new.unit.trim().into(),
        pack: above_zero(new.pack.unwrap_or(1.0), "The pack size")?,
        material: new.material.trim().into(),
        bare_board: new.bare_board,
        comments: text(&new.comments),
        gate,
        ..Default::default()
    };
    if new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty() {
        sources::save(&mut item, None, Quote { shop: new.shop, url: new.url, price: new.price, currency: POUNDS.into() }, false)?;
    }
    p.parts.push(item.clone());
    let mut uses = Vec::new();
    for u in &new.orders {
        let o = open_order(now, &u.order)?;
        put(p, &o.order.key, &item, above_zero(u.quantity, "The quantity")?, None)?;
        uses.push(format!("{} takes {}", number(o), u.quantity));
    }
    Ok(format!("New part {name}{}", if uses.is_empty() { String::new() } else { format!(": {}", uses.join(", ")) }))
}

fn change_part(p: &mut Project, now: &State, change: PartChange) -> Res<String> {
    let view = any_part(now, &change.part)?;
    let i = &view.item;
    let to = part_mut(p, &i.key)?;
    let was = to.clone();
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
    if i.made && (change.material.is_some() || change.bare_board == Some(true)) {
        return Err(format!("{} is made. A material is for filament, and a bare board is bought.", i.name));
    }
    if let Some(material) = change.material {
        to.material = material.trim().into();
        said.push(format!("material {}", or_none(&to.material)));
    }
    if let Some(bare) = change.bare_board {
        to.bare_board = bare;
        said.push(if bare { "a bare circuit board" } else { "not a bare circuit board" }.into());
    }
    if let Some(pack) = change.pack.filter(|p| *p != i.pack) {
        if i.made {
            return Err(format!("{} is made, so it has no pack.", i.name));
        }
        to.pack = above_zero(pack, "The pack size")?;
        said.push(format!("pack of {pack}, was {}", i.pack));
        // The price was for the other pack, and nobody knows what this one costs.
        if sources::forget_prices(to) {
            said.push("price unknown until you set the one for this pack".into());
        }
    }
    if let Some(gate) = change.do_not_order_before {
        let o = gate.map(|g| find_order(now, &g)).transpose()?;
        to.gate = o.map(|o| o.order.key.clone());
        said.push(o.map_or("can be ordered at any time".into(), |o| format!("not to be ordered before {}", number(o))));
    }
    if *to == was {
        return Err(format!("Nothing would change about {}.", i.name));
    }
    Ok(format!("{}: {}", i.name, said.join(", ")))
}

fn or_none(text: &str) -> &str {
    if text.is_empty() { "none" } else { text }
}

fn retire(p: &mut Project, now: &State, part: &str, by: Option<String>, each: Option<f64>) -> Res<String> {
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
            put(p, &o.order.key, &b.item, more + qty * each, Some(o.order.parts.contains_key(key)))?;
        }
        put(p, &o.order.key, &v.item, 0.0, None)?;
        uses.push(number(o));
    }
    let old = part_mut(p, key)?;
    (old.retired, old.replaced_by) = (true, by.map(|b| b.item.key.clone()));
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
        remove_order(p, now, o)?;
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

fn set_parts(p: &mut Project, now: &State, order: &Order, parts: &[Need]) -> Res<String> {
    let mut said = Vec::new();
    for n in parts {
        let i = if n.quantity == 0.0 { any_part(now, &n.part)? } else { live_part(now, &n.part)? };
        if order.item.as_ref() == Some(&i.item.key) {
            return Err(format!("{} can't be a part of itself.", i.item.name));
        }
        put(p, &order.key, &i.item, n.quantity, n.used_up)?;
        let was = order.parts.get(&i.item.key).or(order.needs.get(&i.item.key));
        said.push(match was {
            _ if n.quantity == 0.0 => format!("no {}", i.item.name),
            Some(was) if *was != n.quantity => format!("{} × {}, was {was}", n.quantity, i.item.name),
            _ => format!("{} × {}", n.quantity, i.item.name),
        });
    }
    Ok(said.join("; "))
}

fn add_order(p: &mut Project, now: &State, new: NewOrder) -> Res<String> {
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
    // Never one that was used before.
    let n = p.orders.iter().filter_map(|o| project::number_of(&o.key)).max().unwrap_or(0).max(p.about.last_order) + 1;
    p.about.last_order = n;
    let order = Order {
        key: order_key(n),
        item: made.map(|i| i.item.key.clone()),
        qty: above_zero(new.quantity.unwrap_or(1.0), "The quantity")?,
        name: name.clone(),
        stage: stage(now, &new.stage)?,
        kind: new.kind,
        hold: new.hold.trim().into(),
        comments: text(&new.comments),
        source: new.file.trim().into(),
        after: orders_of(now, &new.after)?,
        steps: steps(&new.steps, &[])?,
        ..Default::default()
    };
    p.orders.push(order.clone());
    let mut said = format!("New works order WO-{n:03} {name}, in {}", order.stage);
    if let Some(kind) = order.kind {
        said += &format!(", kind {kind}");
    }
    if let Some(i) = made {
        said += &format!(", makes {} × {}", order.qty, i.item.name);
    }
    if !new.parts.is_empty() {
        said += &format!("; {}", set_parts(p, now, &order, &new.parts)?);
    }
    Ok(said)
}

fn change_order(p: &mut Project, now: &State, change: OrderChange) -> Res<String> {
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
    if let Some(kind) = change.kind {
        to.kind = kind;
        said.push(kind.map_or("no kind".into(), |k| format!("kind {k}")));
    }
    if let Some(hold) = change.hold {
        to.hold = hold.trim().into();
        said.push(if to.hold.is_empty() { "nothing holds it up any more".into() } else { format!("held up: {}", to.hold) });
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
        to.steps = steps(&given, &o.order.steps)?;
        let lost: Vec<_> = o.order.steps.iter().filter(|s| s.done && !to.steps.iter().any(|x| x.text == s.text)).collect();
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
    let kept = order_mut(p, &to.key)?;
    let status = kept.status;
    *kept = Order { status, ..to };
    Ok(format!("{}: {}", o.title(), said.join(", ")))
}

/// Its number is never used again.
fn remove_order(p: &mut Project, now: &State, o: &OrderView) -> Res<()> {
    let key = &o.order.key;
    // As it is now: retiring a part has changed some already.
    if let Some(x) = p.orders.iter().find(|x| x.after.contains(key)) {
        let x = find_order(now, &x.key)?;
        return Err(format!("{} waits for {}. Change that first.", x.title(), number(o)));
    }
    if let Some(i) = now.items.iter().find(|i| i.item.gate.as_ref() == Some(key) && !i.item.retired) {
        return Err(format!("{} isn't to be ordered before {}. Change that first.", i.item.name, number(o)));
    }
    // Also of one that was removed by hand, or that another copy of the project had.
    p.about.last_order = p.about.last_order.max(o.number);
    p.orders.retain(|x| x.key != *key);
    Ok(())
}

// ------------------------------------------------------------------ model files

/// Takes on a file for a part. It is copied when the project is written. Gives its name.
pub(super) fn add_model(p: &mut Project, i: &ItemView, path: &str) -> Res<String> {
    let from = Path::new(path);
    let Some(name) = from.file_name().map(|n| n.to_string_lossy().into_owned()) else { return Err("That isn't a file.".into()) };
    if !from.is_absolute() {
        return Err(format!("Give the whole path of {path}, from the root of the disk."));
    }
    if !stepview_loader::is_model(from) || name.starts_with('.') {
        return Err("Only STEP, STL, OBJ and 3MF files can be shown.".into());
    }
    // Now, so that a preview finds out too.
    let there = std::fs::File::open(from).and_then(|f| f.metadata()).map_err(|e| format!("Can't read {path}: {e}"))?;
    if !there.is_file() {
        return Err(format!("{path} isn't a file."));
    }
    let files = p.models.entry(i.item.key.clone()).or_default();
    if files.iter().any(|f| f.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} has a model file {name} already. Replace that one, or give this one another name.", i.item.name));
    }
    files.push(ModelFile { name: name.clone(), path: from.into(), version: project::version(&there) });
    Ok(name)
}

/// Takes a model off a part, whether it is in the project or the design. Gives its name.
pub(super) fn drop_model(p: &mut Project, i: &ItemView, which: Option<ModelRef>) -> Res<String> {
    let name = &i.item.name;
    let at = match (which, &i.models[..]) {
        (_, []) => return Err(format!("{name} has no model file.")),
        (None, [_]) => 0,
        (None, all) => return Err(format!("Which model file of {name}: {}?", all.iter().map(called).collect::<Vec<_>>().join("; "))),
        (Some(ModelRef::Id(id)), all) => all.iter().position(|m| m.id == Some(id)).ok_or_else(|| format!("{name} has no model file with the id {id}."))?,
        (Some(ModelRef::Name(n)), all) => all.iter().position(|m| m.name == n).ok_or_else(|| format!("{name} has no model file {n}."))?,
    };
    let m = &i.models[at];
    if m.id.is_some() {
        if let Some(files) = p.models.get_mut(&i.item.key) {
            files.retain(|f| f.name != m.name);
        }
    } else {
        part_mut(p, &i.item.key)?.design_files.retain(|x| x.file != m.name || x.parts != m.parts);
    }
    Ok(m.name.clone())
}

fn called(m: &ModelView) -> String {
    m.id.map_or_else(|| m.name.clone(), |id| format!("{id} ({})", m.name))
}

// ------------------------------------------------------------------ all of them together

/// One after the other, each on what the one before it left. Says what each did.
pub(super) fn apply_all(p: &mut Project, now: &State, edits: Vec<Edit>, view: impl Fn(&Project) -> State) -> Res<Vec<String>> {
    let of = edits.len();
    if of == 0 {
        return Err("What is to change?".into());
    }
    let mut says = Vec::new();
    let mut later: Option<State> = None;
    for (n, edit) in edits.into_iter().enumerate() {
        says.push(apply(p, later.as_ref().unwrap_or(now), edit).map_err(|e| if of == 1 { e } else { format!("Change {} of {of}: {e}", n + 1) })?);
        later = Some(view(p));
    }
    Ok(says)
}

/// Refuses a list in which works orders wait for each other or something is missing, if it wasn't so before.
/// Otherwise gives what the changes bring that is worth a second look.
pub(super) fn judge(before: &State, after: &State) -> Res<Vec<String>> {
    // Missing model files are looked for on the disk, so they are no fault of the change.
    let faults = |s: &State| s.problems.iter().filter(|p| p.todo == CORRECT_IT && !p.soft).map(|p| p.text.clone()).collect::<Vec<_>>();
    let (was, is) = (faults(before), faults(after));
    // By number: one that was there reads differently once a name in it has changed.
    if is.len() > was.len() {
        return Err(is.into_iter().filter(|p| !was.contains(p)).collect::<Vec<_>>().join(" "));
    }
    let was = doubts(before);
    Ok(doubts(after).into_iter().filter(|d| !was.contains(d)).collect())
}

fn doubts(s: &State) -> Vec<String> {
    let mut all: Vec<_> = s.problems.iter().filter(|p| p.soft).map(|p| p.text.clone()).collect();
    for i in s.items.iter().filter(|i| !i.item.retired && i.item.key != s.root) {
        let name = &i.item.name;
        let made: f64 = s.orders.iter().filter(|o| o.order.item.as_ref() == Some(&i.item.key)).map(|o| o.order.qty).sum();
        if i.item.made && !i.item.trial && i.needed > 0.0 && made > i.needed + NEAR {
            all.push(format!("The works orders make {made} of {name}, but {} are needed.", i.needed));
        }
    }
    all
}

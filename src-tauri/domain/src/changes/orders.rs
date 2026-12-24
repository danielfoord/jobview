//! Adding, changing and removing works orders, and what each takes.

use super::Res;
use super::given;
use super::meant::{above_zero, any_part, filled, find_order, live_part, number, open_order, or_none, order_mut, orders_of, stage, text};
use crate::order::{Kind, Order, OrderView, Status, Step, number_of, order_key};
use crate::part::Part;
use crate::{Project, State};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub part: String,
    pub quantity: f64,
    /// False for a tool, or a roll that does for every order. As it was if left out.
    pub used_up: Option<bool>,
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

pub(crate) fn add_order(p: &mut Project, now: &State, new: NewOrder) -> Res<String> {
    let name = filled(&new.name, "The name")?;
    if let Some(o) = now.orders.iter().find(|o| o.order.name.to_lowercase() == name.to_lowercase()) {
        return Err(format!("{} is already called {name}.", number(o)));
    }
    let made = new.makes.map(|m| live_part(now, &m)).transpose()?;
    if let Some(i) = made.filter(|i| !i.part.made) {
        return Err(format!("{} is bought, not made.", i.part.name));
    }
    if new.quantity.is_some() && made.is_none() {
        return Err("A quantity is for an order that makes something. Say what with `makes`.".into());
    }
    // Never one that was used before.
    let n = p.orders.iter().filter_map(|o| number_of(&o.key)).max().unwrap_or(0).max(p.about.last_order) + 1;
    p.about.last_order = n;
    let order = Order {
        key: order_key(n),
        makes: made.map(|i| i.part.key.clone()),
        quantity: above_zero(new.quantity.unwrap_or(1.0), "The quantity")?,
        name: name.clone(),
        stage: stage(now, &new.stage)?,
        kind: new.kind,
        hold: new.hold.trim().into(),
        comments: text(&new.comments),
        file: new.file.trim().into(),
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
        said += &format!(", makes {} × {}", order.quantity, i.part.name);
    }
    if !new.parts.is_empty() {
        said += &format!("; {}", set_parts(p, now, &order, &new.parts)?);
    }
    Ok(said)
}

pub(crate) fn change_order(p: &mut Project, now: &State, change: OrderChange) -> Res<String> {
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
        to.file = file.trim().into();
        said.push(format!("file {}", or_none(&to.file)));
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
    if let Some(quantity) = change.quantity.filter(|q| *q != to.quantity) {
        if to.makes.is_none() {
            return Err(format!("{} makes nothing, so it has no quantity.", number(o)));
        }
        let times = above_zero(quantity, "The quantity")? / to.quantity;
        to.parts.values_mut().for_each(|q| *q *= times);
        said.push(format!("makes {quantity}, was {}, and takes parts for that many", to.quantity));
        to.quantity = quantity;
    }
    if to == o.order {
        return Err(format!("Nothing would change about {}.", o.title()));
    }
    let kept = order_mut(p, &to.key)?;
    let status = kept.status;
    *kept = Order { status, ..to };
    Ok(format!("{}: {}", o.title(), said.join(", ")))
}

pub(crate) fn take_off(p: &mut Project, now: &State, order: &str) -> Res<String> {
    let o = open_order(now, order)?;
    if let Some(made) = o.order.makes.as_ref().and_then(|k| now.parts.iter().find(|i| i.part.key == *k)).filter(|i| !i.part.retired)
        && !now.orders.iter().any(|x| x.order.key != o.order.key && x.order.makes == o.order.makes)
    {
        return Err(format!("{} is the only one that makes {}. Retire that part instead: the order goes with it.", number(o), made.part.name));
    }
    remove_order(p, now, o)?;
    Ok(format!("{} is off the list", o.title()))
}

/// Its number is never used again.
pub(crate) fn remove_order(p: &mut Project, now: &State, o: &OrderView) -> Res<()> {
    let key = &o.order.key;
    // As it is now: retiring a part has changed some already.
    if let Some(x) = p.orders.iter().find(|x| x.after.contains(key)) {
        let x = find_order(now, &x.key)?;
        return Err(format!("{} waits for {}. Change that first.", x.title(), number(o)));
    }
    if let Some(i) = now.parts.iter().find(|i| i.part.do_not_order_before.as_ref() == Some(key) && !i.part.retired) {
        return Err(format!("{} isn't to be ordered before {}. Change that first.", i.part.name, number(o)));
    }
    // Also of one that was removed by hand, or that another copy of the project had.
    p.about.last_order = p.about.last_order.max(o.number);
    p.orders.retain(|x| x.key != *key);
    Ok(())
}

pub(crate) fn change_parts(p: &mut Project, now: &State, order: &str, parts: &[Need]) -> Res<String> {
    let o = open_order(now, order)?;
    if parts.is_empty() {
        return Err("Which parts?".into());
    }
    let said = set_parts(p, now, &o.order, parts)?;
    Ok(format!("{}: {said}", o.title()))
}

fn set_parts(p: &mut Project, now: &State, order: &Order, parts: &[Need]) -> Res<String> {
    let mut said = Vec::new();
    for n in parts {
        let i = if n.quantity == 0.0 { any_part(now, &n.part)? } else { live_part(now, &n.part)? };
        if order.makes.as_ref() == Some(&i.part.key) {
            return Err(format!("{} can't be a part of itself.", i.part.name));
        }
        put(p, &order.key, &i.part, n.quantity, n.used_up)?;
        let was = order.parts.get(&i.part.key).or(order.needs.get(&i.part.key));
        said.push(match was {
            _ if n.quantity == 0.0 => format!("no {}", i.part.name),
            Some(was) if *was != n.quantity => format!("{} × {}, was {was}", n.quantity, i.part.name),
            _ => format!("{} × {}", n.quantity, i.part.name),
        });
    }
    Ok(said.join("; "))
}

/// Sets how many an order takes. 0 takes the part out.
pub(crate) fn put(p: &mut Project, order: &str, part: &Part, quantity: f64, used_up: Option<bool>) -> Res<()> {
    if !(quantity.is_finite() && quantity >= 0.0) {
        return Err(format!("That isn't a quantity of {}.", part.name));
    }
    let o = order_mut(p, order)?;
    let was = if o.parts.contains_key(&part.key) { Some(true) } else { o.needs.contains_key(&part.key).then_some(false) };
    if quantity == 0.0 && was.is_none() {
        return Err(format!("{} doesn't use {}.", o.name, part.name));
    }
    let used_up = used_up.or(was).unwrap_or(!part.shared);
    let (into, out_of) = if used_up { (&mut o.parts, &mut o.needs) } else { (&mut o.needs, &mut o.parts) };
    out_of.shift_remove(&part.key);
    if quantity > 0.0 {
        into.insert(part.key.clone(), quantity);
    } else {
        into.shift_remove(&part.key);
    }
    Ok(())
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

//! Finding what somebody means, and checking what they give.
//!
//! A part goes by its key or its full name; a works order by its number, its key or its name.

use super::Res;
use crate::order::{Order, OrderView};
use crate::part::{ItemView, Part};
use crate::{Project, State};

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

pub(crate) fn any_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    find_part(s, asked, "part", |_| true)
}

/// For something that is to use it from now on.
pub(crate) fn live_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    let i = any_part(s, asked)?;
    if i.item.retired { Err(format!("{} is retired. Bring it back first.", i.item.name)) } else { Ok(i) }
}

/// One whose parts and place in the order of work can still change.
pub(crate) fn open_order<'a>(s: &'a State, asked: &str) -> Res<&'a OrderView> {
    let o = find_order(s, asked)?;
    if o.has_begun() {
        return Err(format!("{} has been started, and its parts are taken from stock. Put it back to not started first.", o.title()));
    }
    Ok(o)
}

pub(crate) fn stage(s: &State, asked: &str) -> Res<String> {
    let found = s.stages.iter().find(|x| x.eq_ignore_ascii_case(asked.trim()));
    found.cloned().ok_or_else(|| format!("There is no stage “{asked}”. There are: {}.", s.stages.join(", ")))
}

pub(crate) fn orders_of(s: &State, asked: &[String]) -> Res<Vec<String>> {
    let mut keys = Vec::new();
    for a in asked {
        let key = &find_order(s, a)?.order.key;
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    Ok(keys)
}

pub(crate) fn filled(text: &str, what: &str) -> Res<String> {
    let text = text.trim();
    if text.is_empty() { Err(format!("{what} can't be empty.")) } else { Ok(text.into()) }
}

pub(crate) fn above_zero(v: f64, what: &str) -> Res<f64> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{what} must be more than 0.")) }
}

/// As the others are written, if there is one like it.
pub(crate) fn category(s: &State, given: &str) -> Res<String> {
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
pub(crate) fn free_name(s: &State, name: &str, but: &str) -> Res<String> {
    let name = filled(name, "The name")?;
    match s.items.iter().find(|i| i.item.key != but && i.item.name.to_lowercase() == name.to_lowercase()) {
        Some(i) if i.item.retired => Err(format!("{name} is there already, but retired. Bring it back instead.")),
        Some(_) => Err(format!("There is already a part called {name}.")),
        None => Ok(name),
    }
}

pub(crate) fn text(comments: &str) -> String {
    comments.replace("\r\n", "\n").trim_end().into()
}

pub(crate) fn or_none(text: &str) -> &str {
    if text.is_empty() { "none" } else { text }
}

pub(crate) fn part_mut<'a>(p: &'a mut Project, key: &str) -> Res<&'a mut Part> {
    p.parts.iter_mut().find(|i| i.key == key).ok_or_else(|| "There is no such part.".into())
}

pub(crate) fn order_mut<'a>(p: &'a mut Project, key: &str) -> Res<&'a mut Order> {
    p.orders.iter_mut().find(|o| o.key == key).ok_or_else(|| "There is no such works order.".into())
}

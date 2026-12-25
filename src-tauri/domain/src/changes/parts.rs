//! Adding, changing, replacing and retiring parts.

use super::Res;
use super::buying::{self, Quote};
use super::given;
use super::meant::{above_zero, any_part, category, find_order, free_name, live_part, number, open_order, or_none, part_mut, stage, text};
use super::orders::{put, remove_order};
use crate::component::Fit;
use crate::part::Part;
use crate::values::{POUNDS, new_key};
use crate::{Project, State};
use serde::Deserialize;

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
    pub fits: Vec<Fit>,
    /// Markdown.
    pub comments: String,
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
    /// All of them.
    pub fits: Option<Vec<Fit>>,
    #[serde(deserialize_with = "given")]
    pub do_not_order_before: Option<Option<String>>,
}

pub(crate) fn add_part(p: &mut Project, now: &State, new: NewPart, today: &str) -> Res<String> {
    let name = free_name(now, &new.name, "")?;
    if new.made && (new.pack.is_some() || new.bare_board || !new.fits.is_empty() || !new.material.is_empty() || new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty())
    {
        return Err(format!("{name} is made, so it has no pack, material, price or shop, and fits nowhere on a board."));
    }
    let gate = new.do_not_order_before.map(|o| find_order(now, &o).map(|o| o.order.key.clone())).transpose()?;
    // Not one that was ever used, or it would come with another part's purchases.
    let taken = p
        .parts
        .iter()
        .map(|i| &i.key)
        .chain(p.purchases.iter().map(|b| &b.part))
        .chain(p.models.keys())
        .chain(p.designs.iter().map(|d| &d.part))
        .map(|k| k.to_lowercase())
        .collect();
    let mut part = Part {
        key: new_key(&name, &taken),
        name: name.clone(),
        made: new.made,
        // What is made is sorted by the stage it is made in.
        category: if new.made { stage(now, &new.category)? } else { category(now, &new.category)? },
        mpn: new.mpn.trim().into(),
        unit: new.unit.trim().into(),
        pack: above_zero(new.pack.unwrap_or(1.0), "The pack size")?,
        material: new.material.trim().into(),
        bare_board: new.bare_board,
        fits: fits(new.fits)?,
        comments: text(&new.comments),
        do_not_order_before: gate,
        ..Default::default()
    };
    if new.price.is_some() || !new.shop.is_empty() || !new.url.is_empty() {
        buying::save_source(&mut part, None, Quote { shop: new.shop, url: new.url, price: new.price, currency: POUNDS.into() }, false, today)?;
    }
    p.parts.push(part.clone());
    let mut uses = Vec::new();
    for u in &new.orders {
        let o = open_order(now, &u.order)?;
        put(p, &o.order.key, &part, above_zero(u.quantity, "The quantity")?, None)?;
        uses.push(format!("{} takes {}", number(o), u.quantity));
    }
    Ok(format!("New part {name}{}", if uses.is_empty() { String::new() } else { format!(": {}", uses.join(", ")) }))
}

pub(crate) fn change_part(p: &mut Project, now: &State, change: PartChange) -> Res<String> {
    let view = any_part(now, &change.part)?;
    let i = &view.part;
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
    if i.made && (change.material.is_some() || change.bare_board == Some(true) || change.fits.as_ref().is_some_and(|f| !f.is_empty())) {
        return Err(format!("{} is made. A material is for filament, and a bare board and components are bought.", i.name));
    }
    if let Some(material) = change.material {
        to.material = material.trim().into();
        said.push(format!("material {}", or_none(&to.material)));
    }
    if let Some(bare) = change.bare_board {
        to.bare_board = bare;
        said.push(if bare { "a bare circuit board" } else { "not a bare circuit board" }.into());
    }
    if let Some(all) = change.fits {
        to.fits = fits(all)?;
        said.push(if to.fits.is_empty() { "fits nowhere on a board".into() } else { format!("fits {}", to.fits.iter().map(Fit::to_string).collect::<Vec<_>>().join(", ")) });
    }
    if let Some(pack) = change.pack.filter(|p| *p != i.pack) {
        if i.made {
            return Err(format!("{} is made, so it has no pack.", i.name));
        }
        to.pack = above_zero(pack, "The pack size")?;
        said.push(format!("pack of {pack}, was {}", i.pack));
        // The price was for the other pack, and nobody knows what this one costs.
        if buying::forget_prices(to) {
            said.push("price unknown until you set the one for this pack".into());
        }
    }
    if let Some(gate) = change.do_not_order_before {
        let o = gate.map(|g| find_order(now, &g)).transpose()?;
        to.do_not_order_before = o.map(|o| o.order.key.clone());
        said.push(o.map_or("can be ordered at any time".into(), |o| format!("not to be ordered before {}", number(o))));
    }
    if *to == was {
        return Err(format!("Nothing would change about {}.", i.name));
    }
    Ok(format!("{}: {}", i.name, said.join(", ")))
}

fn fits(all: Vec<Fit>) -> Res<Vec<Fit>> {
    let mut good: Vec<Fit> = Vec::new();
    for f in all {
        let f = Fit { value: f.value.trim().into(), footprint: f.footprint.trim().into() };
        if f.footprint.is_empty() {
            return Err(format!("Say on which footprint {} goes, such as Resistor_SMD:R_0603_1608Metric.", or_none(&f.value)));
        }
        if !good.contains(&f) {
            good.push(f);
        }
    }
    Ok(good)
}

pub(crate) fn retire(p: &mut Project, now: &State, part: &str, by: Option<String>, each: Option<f64>) -> Res<String> {
    let v = any_part(now, part)?;
    let (key, name) = (&v.part.key, &v.part.name);
    if v.part.retired {
        return Err(format!("{name} is retired already."));
    }
    if *key == now.root {
        return Err(format!("{name} is what the whole list is for."));
    }
    let by = by.map(|b| live_part(now, &b)).transpose()?;
    if by.is_some_and(|b| b.part.key == *key) {
        return Err(format!("{name} can't replace itself."));
    }
    if each.is_some() && by.is_none() {
        return Err("`each` is for a part that takes its place.".into());
    }
    let each = above_zero(each.unwrap_or(1.0), "How many take the place of one")?;
    let (mut uses, mut stay) = (Vec::new(), Vec::new());
    for o in now.orders.iter() {
        let Some(quantity) = o.order.parts.get(key).or(o.order.needs.get(key)) else { continue };
        // What has been started took the old part, and keeps it.
        if o.has_begun() {
            stay.push(number(o));
            continue;
        }
        if let Some(b) = by {
            let more = o.order.parts.get(&b.part.key).or(o.order.needs.get(&b.part.key)).copied().unwrap_or(0.0);
            put(p, &o.order.key, &b.part, more + quantity * each, Some(o.order.parts.contains_key(key)))?;
        }
        put(p, &o.order.key, &v.part, 0.0, None)?;
        uses.push(number(o));
    }
    let old = part_mut(p, key)?;
    (old.retired, old.replaced_by) = (true, by.map(|b| b.part.key.clone()));
    let mut said = match by {
        Some(b) if each != 1.0 => format!("{name} is replaced by {}, {each} for each", b.part.name),
        Some(b) => format!("{name} is replaced by {}", b.part.name),
        None => format!("{name} is not needed any more"),
    };
    if !uses.is_empty() {
        said += &format!(" in {}", uses.join(", "));
    }
    // Making it is no longer needed either.
    for o in now.orders.iter().filter(|o| o.order.makes.as_ref() == Some(key) && !o.has_begun()) {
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

/// Undoes only the retiring.
pub(crate) fn bring_back(p: &mut Project, now: &State, part: &str) -> Res<String> {
    let i = any_part(now, part)?;
    if !i.part.retired {
        return Err(format!("{} isn't retired.", i.part.name));
    }
    let part = part_mut(p, &i.part.key)?;
    (part.retired, part.replaced_by) = (false, None);
    Ok(format!("{} is back on the list", i.part.name))
}

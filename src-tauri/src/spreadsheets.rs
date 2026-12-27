//! The lists as CSV, for a spreadsheet.

use crate::project::{POUNDS, PartView, Source, State, Wait, quoted};
use std::collections::HashMap;

pub fn export(state: &State, what: &str) -> Result<String, String> {
    let mut out = csv::Writer::from_writer(vec![]);
    let bad = |e: csv::Error| e.to_string();
    let money = |v: f64| format!("{v:.2}");
    let number = |key: &str| state.orders.iter().find(|o| o.order.key == key).map(|o| format!("WO-{:03}", o.number)).unwrap_or_default();
    let names: HashMap<&str, &PartView> = state.parts.iter().map(|i| (i.part.key.as_str(), i)).collect();
    match what {
        "buying" => {
            out.write_record([
                "Part",
                "Part number",
                "Category",
                "Needed",
                "Unit",
                "Bought",
                "Arrived",
                "Packs to buy",
                "Pack size",
                "Price a pack",
                "Cost",
                "Supplier",
                "Link",
                "Price date",
                "Wait for",
                "Comments",
                "Source",
                "Price in another currency",
                "Other sources",
            ])
            .map_err(bad)?;
            for v in state.parts.iter().filter(|v| !v.part.made) {
                let i = &v.part;
                let price = v.price.map(|p| if p < 1.0 { format!("{p:.4}") } else { money(p) }).unwrap_or_default();
                out.write_record([
                    &i.name,
                    &i.mpn,
                    &i.category,
                    &v.needed.to_string(),
                    &i.unit,
                    &v.bought.to_string(),
                    &v.arrived.to_string(),
                    &v.packs_to_buy.to_string(),
                    &i.pack.to_string(),
                    &price,
                    &v.price.map(|p| money(p * v.packs_to_buy)).unwrap_or_default(),
                    &v.shop,
                    &v.url,
                    &v.price_date,
                    &i.do_not_order_before.as_deref().filter(|_| !v.released).map(number).unwrap_or_default(),
                    &i.comments,
                    &v.sourcing_text(),
                    &v.sources.first().filter(|s| s.currency != POUNDS).and_then(|s| s.price.map(|p| quoted(p, &s.currency))).unwrap_or_default(),
                    &v.sources.iter().skip(1).map(Source::to_string).collect::<Vec<_>>().join("; "),
                ])
                .map_err(bad)?;
            }
        }
        "bom" => {
            out.write_record([
                "Level",
                "Part",
                "Part number",
                "Quantity",
                "In all",
                "Unit",
                "Known cost of one",
                "Parts without a price",
                "Priced in another currency",
                "Not designed yet",
            ])
            .map_err(bad)?;
            let mut stack: Vec<(usize, &str, f64, f64)> = state.parts.iter().rev().filter(|i| i.part.trial).map(|i| (0, i.part.key.as_str(), 1.0, 1.0)).collect();
            stack.push((0, &state.root, 1.0, 1.0));
            while let Some((level, key, quantity, all)) = stack.pop() {
                let Some(v) = names.get(key) else {
                    let text = format!("{key} (not in the parts list)");
                    out.write_record([&level.to_string(), &text, "", &quantity.to_string(), &all.to_string(), "", "", "1", "0", "0"]).map_err(bad)?;
                    continue;
                };
                out.write_record([
                    level.to_string(),
                    v.part.name.clone(),
                    v.part.mpn.clone(),
                    quantity.to_string(),
                    all.to_string(),
                    v.part.unit.clone(),
                    format!("{:.4}", v.cost.known),
                    v.cost.unpriced.to_string(),
                    v.cost.foreign.to_string(),
                    v.cost.undesigned.to_string(),
                ])
                .map_err(bad)?;
                stack.extend(state.lines.iter().rev().filter(|l| l.parent == key).map(|l| (level + 1, l.child.as_str(), l.quantity, all * l.quantity)));
            }
        }
        "orders" => {
            out.write_record(["Number", "Works order", "Stage", "Quantity", "Status", "Waiting for", "Started", "Finished", "File", "Steps", "Comments", "Kind"]).map_err(bad)?;
            for o in &state.orders {
                let waits: Vec<_> = o
                    .waits
                    .iter()
                    .map(|w| match w {
                        Wait::Order { order } => number(order),
                        Wait::Hold { text } => text.clone(),
                        Wait::Design { part } => format!("The design of {}", names[part.as_str()].part.name),
                        Wait::Trial { part } => format!("The trial piece of {}", names[part.as_str()].part.name),
                        Wait::Part { part, short, .. } => format!("{short} × {}", names[part.as_str()].part.name),
                        Wait::Missing { key } => format!("{key} (not in the list)"),
                    })
                    .collect();
                let steps: Vec<_> = o.order.steps.iter().enumerate().map(|(n, s)| format!("{}. {}", n + 1, s.text)).collect();
                out.write_record([
                    format!("WO-{:03}", o.number),
                    o.order.name.clone(),
                    o.order.stage.clone(),
                    o.order.quantity.to_string(),
                    format!("{:?}", o.status),
                    waits.join("; "),
                    o.order.started_on.clone().unwrap_or_default(),
                    o.order.done_on.clone().unwrap_or_default(),
                    o.order.file.clone(),
                    steps.join("\n"),
                    o.order.comments.clone(),
                    o.order.kind.map(|k| k.to_string()).unwrap_or_default(),
                ])
                .map_err(bad)?;
            }
        }
        _ => return Err(format!("There is no list `{what}`.")),
    }
    String::from_utf8(out.into_inner().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

//! `change_list`: one tool for every change to the list itself, so that several are made together or not at all.

use crate::store::Edit;
use serde_json::{Value, json};

type Res<T> = Result<T, String>;

/// The changes it takes, as a JSON schema: those of [`Edit`].
pub fn changes() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let number = |about: &str| json!({ "type": "number", "description": about });
    let issue = json!({ "type": ["integer", "null"], "description": "Its GitHub issue. null for none" });
    let part = text("Its key, or its full name");
    let order = text("Its number, such as WO-031, or its name");
    let gate = json!({ "type": ["string", "null"], "description": "The works order that must be finished before it is bought. null for none" });
    let after = json!({ "type": "array", "items": order, "description": "The works orders that must be done first. All of them" });
    let steps = json!({ "type": "array", "items": { "type": "string" }, "description": "All of them, in order. A tick stays with a step that is worded the same" });
    let needs = json!({ "type": "array", "minItems": 1, "items": {
        "type": "object", "additionalProperties": false, "required": ["part", "quantity"],
        "properties": { "part": part, "quantity": number("For all that the order makes together. 0 takes the part out"), "used_up": { "type": "boolean", "description": "false for a tool, or a roll that does for every order. As it was if left out" } },
    } });
    let model = json!({ "type": ["integer", "string"], "description": "Its `model` from get_part. May be left out if there is only one" });
    let path = text("The whole path of a STEP, STL, OBJ or 3MF file on this computer. JobView keeps its own copy");
    let one = |what: &str, about: &str, required: &[&str], properties: Value| {
        let mut all = json!({ "do": { "const": what } });
        all.as_object_mut().unwrap().extend(properties.as_object().unwrap().clone());
        let required: Vec<_> = ["do"].iter().chain(required).collect();
        json!({ "type": "object", "description": about, "properties": all, "required": required, "additionalProperties": false })
    };
    json!([
        one(
            "add_part",
            "A new part. Bought, unless `made`.",
            &["name", "category"],
            json!({
                "name": text("With the size or value that tells it from others"),
                "category": text("Such as Fixings or Electronics: use one that list_parts gives. For a made part, the stage it is made in"),
                "made": { "type": "boolean", "description": "Made by a works order, which has to be added too. false if left out" },
                "mpn": text("The maker's part number"), "unit": text("Such as m or g. Empty for pieces"), "pack": number("How many come together. 1 if left out"),
                "price": number("Pounds for one pack, from a shop's page or as the user says. Leave it out if unknown: never an estimate"),
                "shop": text("Where to buy it"), "url": text("The shop's page, https://"), "note": text("What to know when buying it"), "issue": issue, "do_not_order_before": gate,
                "orders": { "type": "array", "description": "The works orders that take it", "items": {
                    "type": "object", "additionalProperties": false, "required": ["order", "quantity"], "properties": { "order": order, "quantity": number("For all that the order makes together") },
                } },
            })
        ),
        one(
            "change_part",
            "Only what is given changes. How many are needed is up to the works orders: set_order_parts. Another pack size makes the price unknown, until set_price sets the one for that pack.",
            &["part"],
            json!({ "part": part, "name": text("The new name"), "category": text("The new kind"), "mpn": text("The maker's part number"), "unit": text("Such as m or g. Empty for pieces"), "pack": number("How many come together"),
                "note": text("Empty removes it"), "issue": issue, "do_not_order_before": gate }),
        ),
        one(
            "retire_part",
            "A part that is replaced by another, or not needed. It leaves the buying list, the totals and the works orders that haven't been started. Its purchases stay. The orders that make it go too.",
            &["part"],
            json!({ "part": part, "replaced_by": text("The part that takes its place in every works order: key or full name. Leave it out if it just isn't needed"), "each": number("How many of the new one for one of the old. 1 if left out") })
        ),
        one("bring_back_part", "Undoes retiring a part. The works orders don't take it again by themselves.", &["part"], json!({ "part": part })),
        one(
            "set_order_parts",
            "How many a works order takes of a part, a part it takes as well, or one it no longer takes. Parts not named stay.",
            &["order", "parts"],
            json!({ "order": order, "parts": needs })
        ),
        one(
            "add_order",
            "A new works order.",
            &["name", "stage", "steps"],
            json!({
                "name": text("What is done"), "stage": text("One of the stages, as list_orders gives them"), "steps": steps, "after": after, "parts": needs, "issue": issue,
                "makes": text("The made part that it makes. Leave it out for a check or a decision"), "quantity": number("How many it makes. 1 if left out"),
                "hold": text("Why it can't be done yet, such as a design that is missing"), "plan_note": text("Shown at its top"), "file": text("The project's file that it is about"),
            })
        ),
        one(
            "change_order",
            "Only what is given changes.",
            &["order"],
            json!({ "order": order, "name": text("The new name"), "stage": text("One of the stages"), "steps": steps, "after": after, "issue": issue, "quantity": number("How many it makes. Its parts go up and down with it"),
                "hold": text("Why it can't be done yet. Empty if nothing holds it up"), "plan_note": text("Shown at its top. Empty removes it"), "file": text("The project's file that it is about") }),
        ),
        one("remove_order", "Takes a works order that hasn't been started off the list.", &["order"], json!({ "order": order })),
        one(
            "set_notes",
            "Replaces the user's notes on a works order, all of them: read them with get_order first, and keep what is still true.",
            &["order", "text"],
            json!({ "order": order, "text": text("Empty removes them") })
        ),
        one("add_model", "A 3D model for a part.", &["part", "path"], json!({ "part": part, "path": path })),
        one("replace_model", "Another file in place of one.", &["part", "path"], json!({ "part": part, "model": model, "path": path })),
        one(
            "remove_model",
            "Takes a model off a part. JobView's copy is deleted; the project's own files stay where they are.",
            &["part"],
            json!({ "part": part, "model": model })
        ),
    ])
}

/// Says which change is wrong: with many, the reason alone doesn't tell.
pub fn read(changes: Vec<Value>) -> Res<Vec<Edit>> {
    let of = changes.len();
    changes.into_iter().enumerate().map(|(n, c)| serde_json::from_value(c).map_err(|e| if of == 1 { e.to_string() } else { format!("Change {}: {e}", n + 1) })).collect()
}

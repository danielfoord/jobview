//! `change_list`: one tool for every change to the list itself, so that several are made together or not at all.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

type Res<T> = Result<T, String>;

/// One kind of change, as a JSON schema.
pub fn one(what: &str, about: &str, required: &[&str], properties: Value) -> Value {
    let mut all = json!({ "do": { "const": what } });
    all.as_object_mut().unwrap().extend(properties.as_object().unwrap().clone());
    let required: Vec<_> = ["do"].iter().chain(required).collect();
    json!({ "type": "object", "description": about, "properties": all, "required": required, "additionalProperties": false })
}

/// The changes it takes, as a JSON schema: those of `Edit`.
pub fn changes() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let number = |about: &str| json!({ "type": "number", "description": about });
    let comments = text("What to know about it, in Markdown, with a line break where there is one here");
    let part = text("Its key, or its full name");
    let order = text("Its number, such as WO-031, or its name");
    let gate = json!({ "type": ["string", "null"], "description": "The works order that must be finished before it is bought. null for none" });
    let after = json!({ "type": "array", "items": order, "description": "The works orders that must be done first. All of them" });
    let material = text("For filament only: PLA, PETG and so on. All the filament of one print has the same");
    let bare = json!({ "type": "boolean", "description": "true for a circuit board without its components" });
    let fits = json!({ "type": "array", "description": "Which components on circuit boards it is, if they have no part number there: `on_the_board` from get_part of a board has them. All of them. Empty for none", "items": {
        "type": "object", "additionalProperties": false, "required": ["footprint"],
        "properties": { "value": text("As on the board, such as 10k. Leave it out if any will do, as for a connector, whose value says what it is for"), "footprint": text("With its library, such as Resistor_SMD:R_0603_1608Metric") },
    } });
    let kind = json!({ "enum": ["decide", "design", "print", "solder", "assemble", "check", null], "description": "What sort of work it is. print: one print file, from filament. solder: components onto a circuit board. assemble: other parts put together. decide, design and check make nothing. null if none of them fits, such as sawing" });
    let steps = json!({ "type": "array", "items": { "type": "string" }, "description": "All of them, in order. A tick stays with a step that is worded the same" });
    let needs = json!({ "type": "array", "minItems": 1, "items": {
        "type": "object", "additionalProperties": false, "required": ["part", "quantity"],
        "properties": { "part": part, "quantity": number("For all that the order makes together. 0 takes the part out"), "used_up": { "type": "boolean", "description": "false for a tool, or a roll that does for every order. As it was if left out" } },
    } });
    let model = json!({ "type": ["integer", "string"], "description": "Its `model` from get_part. May be left out if there is only one" });
    let path = text(
        "A STEP, STL, OBJ, 3MF or KiCad file. One in the design's repository, by its path from `design_folder` or its whole path, is linked: JobView always shows it as it is there. Any other, by its whole path, is copied into the project, and a KiCad file can't be",
    );
    let names = json!({ "type": "array", "items": { "type": "string" }, "description": "Only for a file of the design: which things in it are this part, by the start of their names in the STEP file. JobView shows them in orange. Left out: the whole file, or as it was if it is the same file" });
    json!([
        one(
            "add_part",
            "A new part. Bought, unless `made`.",
            &["name", "category"],
            json!({
                "name": text("With the size or value that tells it from others"),
                "category": text("Such as Fixings or Electronics: use one that list_parts gives. For a made part, the stage it is made in"),
                "made": { "type": "boolean", "description": "Made by a works order, which has to be added too. false if left out" },
                "mpn": text("The maker's part number"), "unit": text("Such as m or g. Empty for pieces"), "pack": number("How many come together. 1 if left out"), "material": material, "bare_board": bare, "fits": fits,
                "price": number("Pounds for one pack, from a shop's page or as the user says. Leave it out if unknown: never an estimate"),
                "shop": text("Where to buy it"), "url": text("The shop's page, https://"), "comments": comments, "do_not_order_before": gate,
                "orders": { "type": "array", "description": "The works orders that take it", "items": {
                    "type": "object", "additionalProperties": false, "required": ["order", "quantity"], "properties": { "order": order, "quantity": number("For all that the order makes together") },
                } },
            })
        ),
        one(
            "change_part",
            "Only what is given changes. How many are needed is up to the works orders: set_order_parts. Another pack size makes the price unknown, until set_price sets the one for that pack.",
            &["part"],
            json!({ "part": part, "name": text("The new name"), "category": text("The new kind"), "mpn": text("The maker's part number"), "unit": text("Such as m or g. Empty for pieces"), "pack": number("How many come together"), "material": material, "bare_board": bare, "fits": fits,
                "do_not_order_before": gate }),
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
                "name": text("What is done"), "stage": text("One of the stages, as list_orders gives them"), "kind": kind, "steps": steps, "after": after, "parts": needs, "comments": comments,
                "makes": text("The made part that it makes. Leave it out for a check or a decision"), "quantity": number("How many it makes. 1 if left out"),
                "hold": text("Why it can't be done yet, such as a design that is missing"), "file": text("The design's file that it is about"),
            })
        ),
        one(
            "change_order",
            "Only what is given changes.",
            &["order"],
            json!({ "order": order, "name": text("The new name"), "stage": text("One of the stages"), "kind": kind, "steps": steps, "after": after, "quantity": number("How many it makes. Its parts go up and down with it"),
                "hold": text("Why it can't be done yet. Empty if nothing holds it up"), "file": text("The design's file that it is about") }),
        ),
        one("remove_order", "Takes a works order that hasn't been started off the list.", &["order"], json!({ "order": order })),
        one(
            "set_comments",
            "Sets the comments on a works order or a part, or with `add` puts a text under them. Name either the order or the part. Without `add` it replaces all of them: read them with get_order or get_part first, and keep what is still true.",
            &["text"],
            json!({ "order": order, "part": part, "text": text("Markdown. Empty removes them"), "add": { "type": "boolean", "description": "true: under what is there. false if left out" },
                "was": text("What they were when you read them. The change is refused if somebody has changed them since") })
        ),
        one(
            "set_printer",
            "What the project's prints are made on, so that JobView can test whether they fit. Ask the user which printer they have, and take the size from its maker.",
            &["name", "size"],
            json!({ "name": text("Maker and model"), "size": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" }, "description": "Width, depth and height that it can print, in mm" } })
        ),
        one(
            "add_model",
            "A file that shows a part. Link the design's own file rather than a copy of it.",
            &["part", "path"],
            json!({ "part": part, "path": path, "names": names })
        ),
        one(
            "replace_model",
            "Another file in place of one, or the same one with other names.",
            &["part", "path"],
            json!({ "part": part, "model": model, "path": path, "names": names })
        ),
        one(
            "remove_model",
            "Takes a model off a part. A copy in the project is deleted. Of a file of the design, only the link goes.",
            &["part"],
            json!({ "part": part, "model": model })
        ),
    ])
}

/// Says which change is wrong: with many, the reason alone doesn't tell.
pub fn read<T: DeserializeOwned>(changes: Vec<Value>) -> Res<Vec<T>> {
    let of = changes.len();
    changes.into_iter().enumerate().map(|(n, c)| serde_json::from_value(c).map_err(|e| if of == 1 { e.to_string() } else { format!("Change {}: {e}", n + 1) })).collect()
}

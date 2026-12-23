//! `jobview mcp`: lets Claude Code, or another MCP client, read and record what the app shows.
//!
//! One JSON message a line, on standard input and output: https://modelcontextprotocol.io. It uses the same
//! database and the same rules as the window, which shows a change within a second. It never talks to GitHub: it
//! says which issue everything belongs to, and the client does the rest.

use crate::backup::{Backup, Stand};
use crate::store::{Bought, By, Change, Done, ItemView, OrderView, POUNDS, Quote, Source, State, Status, Store, Wait, find_order, find_part};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

mod edits;

type Res<T> = Result<T, String>;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "JobView keeps the parts list, purchases and works orders of a build on this computer. \
The project's GitHub issues hold the discussion; JobView holds what has been bought, made and finished. \
To compare the two, call `issues` and set it against `gh issue list` in the project's repository: an issue is ready to close when `settled` is true. \
Several works orders and parts can share one issue. Read the issue's own acceptance criteria before proposing to close it, and ask the user first. \
Record only what the user says or an issue shows has happened: never tick a step, record a purchase or set a price on a guess. \
When a design changes, change the list with `change_list`: parts, what each works order takes, the works orders, notes and models. \
Put all that belongs together in one call. Call it with `preview` first, show the user what it says it would do, with the doubts and the money, and call it again with `preview` false only once they agree. \
Take quantities and part numbers from the design or the user, never from a guess, and don't write to the database any other way. \
If the backup in `overview` is `found` and `fresh`, the database was lost: record nothing, and tell the user to open JobView and restore it. If the backup failed or has an `upload_error`, tell the user once. \
In `overview`, `repository` has the commits since the one the list was made from, as of when JobView's window last asked GitHub. Look at them in the project's folder to see whether they change parts or quantities, and propose that with `change_list`; don't say the list is wrong before you have. \
If `overview` lists `problems`, the parts list has a fault: tell the user once. \
A source is a real shop or page that sells the part, never a guess. A price in another currency is kept as quoted: never convert it. Totals are in pounds and count such parts as `foreign`. \
An unknown price stays unknown, and a total is only complete if `to_spend_complete` says so. Nothing here orders anything.";

/// Answers until the client closes the connection.
pub fn serve(store: &mut Store, backup: &Backup) -> Res<()> {
    store.by = By::Mcp;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str(&line) {
            Ok(message) => answer(store, backup, &message),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(answer) = answer {
            writeln!(out, "{answer}").and_then(|()| out.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn answer(store: &mut Store, backup: &Backup, message: &Value) -> Option<Value> {
    // Without an id it's a notice, which gets no answer.
    let id = message.get("id")?;
    let params = &message["params"];
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            json!({
                "protocolVersion": VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "jobview", "title": "JobView", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let arguments = if params["arguments"].is_null() { json!({}) } else { params["arguments"].clone() };
            // A refusal is for the model to read, so it isn't an error of the protocol.
            let (text, refused) = match call(store, backup, params["name"].as_str().unwrap_or_default(), arguments) {
                Ok(value) => (value.to_string(), false),
                Err(e) => (e, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": refused })
        }
        method => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("There is no method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn tools() -> Value {
    let order = json!({ "type": "string", "description": "Its number, such as WO-031, or its key" });
    let part = json!({ "type": "string", "description": "Its key, or its full name" });
    let issue = json!({ "type": "integer", "description": "Only what belongs to this GitHub issue" });
    let currency = json!({ "type": "string", "description": "Three letters, such as USD, as the shop quotes it. Pounds if left out" });
    let date = json!({ "type": "string", "description": "YYYY-MM-DD. Today if left out" });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str], reads: bool| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
            "annotations": { "readOnlyHint": reads, "destructiveHint": name.starts_with("remove_") || name == "change_list", "openWorldHint": false },
        })
    };
    json!([
        tool(
            "overview",
            "How the build stands: orders by status, what can start now, what is in progress, deliveries on their way, the money, the backup, and what has changed in the project's repository since the list was made from it.",
            json!({}),
            &[],
            true
        ),
        tool(
            "issues",
            "Everything in JobView by GitHub issue: its works orders and parts and how far they are. `settled` is true when all its orders are done and all its parts are here. Compare with `gh issue list`.",
            json!({ "issue": issue }),
            &[],
            true
        ),
        tool(
            "list_orders",
            "Works orders in the order they are done, with what each waits for.",
            json!({ "status": { "enum": ["waiting", "ready", "started", "done"] }, "stage": { "type": "string" }, "issue": issue }),
            &[],
            true
        ),
        tool(
            "get_order",
            "One works order in full: numbered steps and which are ticked, parts and what is missing, notes, and what it opens the way to.",
            json!({ "order": order }),
            &["order"],
            true
        ),
        tool(
            "list_parts",
            "Bought parts with quantities, prices and shops. `sourcing` says how far each is from being found: `found`, `no_link` (a shop only), `no_shop` or `nothing_found`. `sources` has every shop; the first is the one it is bought from. `price` is in pounds, so null if that one quotes another currency.",
            json!({ "show": { "enum": ["to_buy", "on_the_way", "here", "no_price", "no_source", "retired", "all"], "description": "to_buy if left out. Only retired and all have those that are retired. no_source: still to buy, without a shop or a link" }, "search": { "type": "string" }, "issue": issue }),
            &[],
            true
        ),
        tool("get_part", "One part, bought or made, in full: what takes it, its note, model files, price and purchases.", json!({ "part": part }), &["part"], true),
        tool(
            "change_list",
            "Change the list itself: add, change, replace or retire parts, say what a works order takes, add, change or remove works orders, edit notes, and give parts 3D models. \
             The changes are made in order, all of them or none if one is refused, so a later one can name what an earlier one added. \
             It gives what each does in words, what is doubtful about the result, and the money before and after. The user can undo it in the app's History, apart from notes and model files.",
            json!({
                "changes": { "type": "array", "minItems": 1, "items": { "oneOf": edits::changes() } },
                "preview": { "type": "boolean", "description": "true, also if left out: only tells what would happen. false makes the changes: only after the user has agreed to the preview" },
            }),
            &["changes"],
            false
        ),
        tool(
            "set_order_status",
            "Start a works order that is ready (takes its parts out of stock), finish one whose steps are all ticked, or put it back to not started.",
            json!({ "order": order, "action": { "enum": ["start", "finish", "reopen"] } }),
            &["order", "action"],
            false
        ),
        tool(
            "tick_steps",
            "Tick steps of a started works order, or take the ticks away.",
            json!({ "order": order, "steps": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 1, "description": "Their numbers, from get_order" }, "done": { "type": "boolean", "description": "true if left out" } }),
            &["order", "steps"],
            false
        ),
        tool(
            "add_note",
            "Add a line to the user's notes on a works order: measurements, problems, changes. What is there stays: `change_list` can edit or remove it.",
            json!({ "order": order, "text": { "type": "string" } }),
            &["order", "text"],
            false
        ),
        tool(
            "record_purchases",
            "Record what the user has bought. All of it, or nothing if one line is refused.",
            json!({ "lines": { "type": "array", "minItems": 1, "items": { "type": "object", "additionalProperties": false, "required": ["part"], "properties": { "part": part, "packs": { "type": "number", "description": "How many packs. All that are still to buy if left out" }, "paid": { "type": "number", "description": "Pounds for all of them together. Leave it out if unknown" }, "shop": { "type": "string", "description": "The listed shop if left out" } } } }, "date": date, "arrived": { "type": "boolean", "description": "Already here. false if left out" } }),
            &["lines"],
            false
        ),
        tool(
            "record_arrival",
            "Mark purchases as arrived, by the ids that list_parts or overview gives.",
            json!({ "purchases": { "type": "array", "items": { "type": "integer" }, "minItems": 1 }, "date": date }),
            &["purchases"],
            false
        ),
        tool("remove_purchase", "Take a purchase that was recorded by mistake off the list.", json!({ "purchase": { "type": "integer" } }), &["purchase"], false),
        tool(
            "set_price",
            "Set the price of a bought part, from a shop's page or as the user says. Never an estimate. It is for the source with that shop, or else for the first one. To add a shop next to it, use set_source.",
            json!({ "part": part, "price": { "type": "number", "description": "For one pack" }, "currency": currency, "shop": { "type": "string" }, "url": { "type": "string", "description": "The shop's page, https://" } }),
            &["part", "price"],
            false
        ),
        tool(
            "set_source",
            "Record where a bought part can be bought. A price isn't needed: leave it out if the shop shows none. Adds a source, or with `source` changes that one and keeps what is left out.",
            json!({ "part": part, "source": { "type": "integer", "description": "The id of the one to change, from list_parts" }, "shop": { "type": "string" }, "url": { "type": "string", "description": "The shop's page, https://" }, "price": { "type": ["number", "null"], "description": "For one pack, as quoted. null: unknown" }, "currency": currency, "first": { "type": "boolean", "description": "true: buy it from this one" } }),
            &["part"],
            false
        ),
        tool(
            "remove_source",
            "Take a source off a part, for example a shop that no longer has it.",
            json!({ "part": part, "source": { "type": "integer", "description": "Its id, from list_parts" } }),
            &["part", "source"],
            false
        ),
        tool(
            "set_nothing_found",
            "Note that somebody searched for a part and found nothing, with today's date. Only for a part without a source, and only after a real search. Adding a source takes it back.",
            json!({ "part": part, "note": { "type": "string", "description": "Where was searched, and what for" }, "searched": { "type": "boolean", "description": "false takes the note back. true if left out" } }),
            &["part"],
            false
        ),
    ])
}

/// What the tools take. A misspelt name is refused, not ignored.
#[derive(Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case", deny_unknown_fields)]
enum Call {
    Overview {},
    Issues { issue: Option<u32> },
    ListOrders { status: Option<Status>, stage: Option<String>, issue: Option<u32> },
    GetOrder { order: String },
    ListParts { show: Option<Show>, search: Option<String>, issue: Option<u32> },
    GetPart { part: String },
    ChangeList { changes: Vec<Value>, preview: Option<bool> },
    SetOrderStatus { order: String, action: Action },
    TickSteps { order: String, steps: Vec<usize>, done: Option<bool> },
    AddNote { order: String, text: String },
    RecordPurchases { lines: Vec<Line>, date: Option<String>, arrived: Option<bool> },
    RecordArrival { purchases: Vec<i64>, date: Option<String> },
    RemovePurchase { purchase: i64 },
    SetPrice { part: String, price: f64, currency: Option<String>, shop: Option<String>, url: Option<String> },
    SetSource(SetSource),
    RemoveSource { part: String, source: i64 },
    SetNothingFound { part: String, note: Option<String>, searched: Option<bool> },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSource {
    part: String,
    source: Option<i64>,
    shop: Option<String>,
    url: Option<String>,
    /// Null, which makes it unknown, isn't the same as nothing said.
    #[serde(default, deserialize_with = "given")]
    price: Option<Option<f64>>,
    currency: Option<String>,
    first: Option<bool>,
}

fn given<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::deserialize(from).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Start,
    Finish,
    Reopen,
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Show {
    #[default]
    ToBuy,
    OnTheWay,
    Here,
    NoPrice,
    Retired,
    NoSource,
    All,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    part: String,
    packs: Option<f64>,
    paid: Option<f64>,
    shop: Option<String>,
}

fn call(store: &mut Store, backup: &Backup, name: &str, mut arguments: Value) -> Res<Value> {
    arguments.as_object_mut().ok_or("The arguments must be an object.")?.insert("tool".into(), name.into());
    let call: Call = serde_json::from_value(arguments).map_err(|e| e.to_string())?;
    let s = store.state()?;
    Ok(match call {
        Call::Overview {} => overview(&s, backup),
        Call::Issues { issue } => issues(&s, issue),
        Call::ListOrders { status, stage, issue } => {
            let fits = |o: &&OrderView| {
                status.is_none_or(|x| x == o.status) && stage.as_ref().is_none_or(|x| x.eq_ignore_ascii_case(&o.order.stage)) && (issue.is_none() || issue == o.order.issue)
            };
            json!(s.orders.iter().filter(fits).map(|o| brief(&s, o)).collect::<Vec<_>>())
        }
        Call::GetOrder { order } => whole(&s, find_order(&s, &order)?),
        Call::ListParts { show, search, issue } => {
            let show = show.unwrap_or_default();
            let search = search.unwrap_or_default().to_lowercase();
            let fits = |i: &&ItemView| {
                let shown = match show {
                    Show::ToBuy => i.packs_to_buy > 0.0,
                    Show::OnTheWay => i.bought > i.arrived,
                    Show::Here => i.arrived > 0.0,
                    Show::Retired => i.item.retired,
                    Show::NoPrice => i.packs_to_buy > 0.0 && i.item.price.is_none() && !i.is_foreign(),
                    Show::NoSource => i.no_source,
                    Show::All => true,
                };
                let named = || [&i.item.name, &i.item.key, &i.item.supplier, &i.item.category].iter().any(|t| t.to_lowercase().contains(&search));
                !i.item.made && shown && named() && (issue.is_none() || issue == i.item.issue)
            };
            json!(s.items.iter().filter(fits).map(|i| part(&s, i)).collect::<Vec<_>>())
        }
        Call::GetPart { part } => whole_part(&s, find_part(&s, &part, "part", |_| true)?),
        Call::ChangeList { changes, preview } => {
            let preview = preview.unwrap_or(true);
            let done = store.make(Change::Edit { edits: edits::read(changes)? }, preview)?;
            changed(&s, &done, preview)
        }
        Call::SetOrderStatus { order, action } => {
            let order = find_order(&s, &order)?.order.key.clone();
            let change = match action {
                Action::Start => Change::Start { order: order.clone() },
                Action::Finish => Change::Finish { order: order.clone() },
                Action::Reopen => Change::Reopen { order: order.clone() },
            };
            let s = store.change(change)?;
            whole(&s, find_order(&s, &order)?)
        }
        Call::TickSteps { order, steps, done } => {
            let o = find_order(&s, &order)?;
            // All the numbers first: a wrong one must not leave half of them ticked.
            let texts = steps.iter().map(|n| n.checked_sub(1).and_then(|n| o.order.steps.get(n)).cloned().ok_or(format!("There is no step {n}."))).collect::<Res<Vec<_>>>()?;
            for step in texts {
                store.change(Change::Step { order: o.order.key.clone(), step, done: done.unwrap_or(true) })?;
            }
            let s = store.state()?;
            whole(&s, find_order(&s, &order)?)
        }
        Call::AddNote { order, text } => {
            let o = find_order(&s, &order)?;
            let text = [o.my_note.trim_end(), text.trim()].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join("\n");
            let s = store.change(Change::Note { order: o.order.key.clone(), text })?;
            json!({ "order": number(find_order(&s, &order)?), "notes": find_order(&s, &order)?.my_note })
        }
        Call::RecordPurchases { lines, date, arrived } => {
            let mut bought = Vec::new();
            for l in lines {
                let i = bought_part(&s, &l.part)?;
                let packs = l.packs.unwrap_or(i.packs_to_buy);
                if packs <= 0.0 {
                    return Err(format!("Nothing is left to buy of {}. Say how many packs were bought.", i.item.name));
                }
                bought.push(Bought { item: i.item.key.clone(), packs, paid: l.paid, supplier: l.shop.unwrap_or_else(|| i.item.supplier.clone()) });
            }
            let keys: Vec<_> = bought.iter().map(|b| b.item.clone()).collect();
            let s = store.change(Change::Buy { lines: bought, date: day(store, date)?, arrived: arrived.unwrap_or(false) })?;
            json!(s.items.iter().filter(|i| keys.contains(&i.item.key)).map(|i| part(&s, i)).collect::<Vec<_>>())
        }
        Call::RecordArrival { purchases, date } => {
            let s = store.change(Change::Arrive { ids: purchases.clone(), date: day(store, date)? })?;
            let keys: Vec<_> = s.purchases.iter().filter(|p| purchases.contains(&p.id)).map(|p| &p.item).collect();
            json!(s.items.iter().filter(|i| keys.contains(&&i.item.key)).map(|i| part(&s, i)).collect::<Vec<_>>())
        }
        Call::RemovePurchase { purchase } => {
            store.change(Change::Unbuy { id: purchase })?;
            json!({ "removed": purchase })
        }
        Call::SetPrice { part: key, price, currency, shop, url } => {
            let i = bought_part(&s, &key)?;
            let named = |x: &&Source| shop.as_ref().is_some_and(|shop| x.shop.eq_ignore_ascii_case(shop.trim()));
            let of = i.sources.iter().find(named).or(i.sources.first());
            // Another shop's link would lead to the wrong page.
            let old_url = of.filter(|x| shop.is_none() || x.shop.is_empty() || named(x)).map(|x| x.url.clone());
            let quote = Quote {
                shop: of.filter(named).map(|x| x.shop.clone()).or(shop.clone()).or(of.map(|x| x.shop.clone())).unwrap_or_default(),
                url: url.or(old_url).unwrap_or_default(),
                price: Some(price),
                currency: currency.unwrap_or_default(),
            };
            let s = store.change(Change::Source { item: i.item.key.clone(), id: of.map(|x| x.id), quote, first: false })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::SetSource(SetSource { part: key, source, shop, url, price, currency, first }) => {
            let i = bought_part(&s, &key)?;
            let old = source.map(|id| i.sources.iter().find(|x| x.id == id).ok_or(format!("{} has no source {id}. list_parts has them.", i.item.name))).transpose()?;
            // A price and its currency belong together: the one mustn't change what the other means.
            let unclear = match (&price, &currency) {
                (Some(Some(_)), None) => old.is_some_and(|x| x.currency != POUNDS),
                (None, Some(c)) => old.is_some_and(|x| x.price.is_some() && !x.currency.eq_ignore_ascii_case(c.trim())),
                _ => false,
            };
            if unclear {
                return Err("Give both the price and its currency.".into());
            }
            let quote = Quote {
                shop: shop.or(old.map(|x| x.shop.clone())).unwrap_or_default(),
                url: url.or(old.map(|x| x.url.clone())).unwrap_or_default(),
                price: price.unwrap_or(old.and_then(|x| x.price)),
                currency: currency.or(old.map(|x| x.currency.clone())).unwrap_or_default(),
            };
            let s = store.change(Change::Source { item: i.item.key.clone(), id: source, quote, first: first.unwrap_or(false) })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::RemoveSource { part: key, source } => {
            let s = store.change(Change::RemoveSource { item: bought_part(&s, &key)?.item.key.clone(), id: source })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::SetNothingFound { part: key, note, searched } => {
            let note = searched.unwrap_or(true).then(|| note.unwrap_or_default());
            let s = store.change(Change::Searched { item: bought_part(&s, &key)?.item.key.clone(), note })?;
            part(&s, bought_part(&s, &key)?)
        }
    })
}

fn day(store: &Store, given: Option<String>) -> Res<String> {
    given.map_or_else(|| store.today(), Ok)
}

fn number(o: &OrderView) -> String {
    format!("WO-{:03}", o.number)
}

fn bought_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    find_part(s, asked, "bought part", |i| !i.item.made)
}

/// What came of a call of `change_list`, or would.
fn changed(before: &State, done: &Done, preview: bool) -> Value {
    let money = |s: &State| json!({ "to_spend": s.money.to_spend, "parts_without_a_price": s.money.unpriced, "parts_not_priced_in_pounds": s.money.foreign });
    json!({
        "made": !preview, "changes": done.says, "doubts": done.doubts, "still_to_buy": { "before": money(before), "after": money(&done.state) },
        "next": if preview { "Nothing is changed yet. Show this to the user, and call again with preview false if they agree." } else { "Done. An open window of JobView shows it." },
    })
}

fn name(s: &State, key: &str) -> String {
    s.items.iter().find(|i| i.item.key == key).map_or(key, |i| &i.item.name).into()
}

fn brief(s: &State, o: &OrderView) -> Value {
    let waits: Vec<_> = o.waits.iter().map(|w| wait(s, w)).collect();
    json!({
        "order": number(o), "key": o.order.key, "name": o.order.name, "stage": o.order.stage, "issue": o.order.issue, "status": o.status,
        "steps_done": format!("{} of {}", o.ticked.iter().filter(|t| **t).count(), o.ticked.len()), "waits_for": waits,
        "parts_without_a_source": o.no_source.iter().map(|k| name(s, k)).collect::<Vec<_>>(),
    })
}

fn wait(s: &State, w: &Wait) -> String {
    match w {
        Wait::Order { order } => s.orders.iter().find(|o| o.order.key == *order).map_or(order.clone(), |o| format!("{} {}", number(o), o.order.name)),
        Wait::Part { item, short, coming } if *coming > 0.0 => format!("{short} of {}, {coming} on the way", name(s, item)),
        Wait::Part { item, short, .. } => format!("{short} of {}", name(s, item)),
        Wait::Hold { text } => text.clone(),
        Wait::Missing { key } => format!("{key}, which isn't in the list"),
    }
}

fn whole(s: &State, o: &OrderView) -> Value {
    let mut v = brief(s, o);
    let steps: Vec<_> = o.order.steps.iter().zip(&o.ticked).enumerate().map(|(n, (text, done))| json!({ "step": n + 1, "text": text, "done": done })).collect();
    let takes = |(key, qty): (&String, &f64), used_up: bool| json!({ "part": name(s, key), "key": key, "quantity": qty, "used_up": used_up });
    let parts: Vec<_> = o.order.parts.iter().map(|p| takes(p, true)).chain(o.order.needs.iter().map(|p| takes(p, false))).collect();
    let next: Vec<_> = s
        .orders
        .iter()
        .filter(|l| l.order.after.contains(&o.order.key) || o.order.item.as_ref().is_some_and(|i| l.order.parts.contains_key(i)))
        .map(|l| format!("{} {}", number(l), l.order.name))
        .collect();
    v["steps"] = json!(steps);
    v["parts"] = json!(parts);
    v["opens_the_way_to"] = json!(next);
    v["notes"] = json!(o.my_note);
    v["plan_note"] = json!(o.order.note);
    v["hold"] = json!(o.order.hold);
    v["after"] = json!(o.order.after.iter().map(|a| s.orders.iter().find(|x| x.order.key == *a).map_or(a.clone(), OrderView::title)).collect::<Vec<_>>());
    v["makes"] = json!(o.order.item.as_ref().map(|i| json!({ "part": name(s, i), "quantity": o.order.qty })));
    v["file"] = json!(o.order.source);
    v["issue_url"] = json!(url(s, o.order.issue));
    v["started_on"] = json!(o.started_on);
    v["done_on"] = json!(o.done_on);
    v
}

fn url(s: &State, issue: Option<u32>) -> Option<String> {
    issue.filter(|_| !s.tracker.is_empty()).map(|n| format!("{}{n}", s.tracker))
}

fn part(s: &State, i: &ItemView) -> Value {
    let purchases: Vec<_> = s
        .purchases
        .iter()
        .filter(|p| p.item == i.item.key)
        .map(|p| json!({ "id": p.id, "quantity": p.qty, "paid": p.paid, "shop": p.supplier, "ordered_on": p.ordered_on, "arrived_on": p.arrived_on }))
        .collect();
    let wait = i.item.gate.as_ref().filter(|_| !i.released && i.packs_to_buy > 0.0).and_then(|g| s.orders.iter().find(|o| o.order.key == *g)).map(number);
    json!({
        "part": i.item.name, "key": i.item.key, "category": i.item.category, "issue": i.item.issue, "unit": i.item.unit, "needed": i.needed, "here": i.arrived, "on_the_way": i.bought - i.arrived,
        "packs_to_buy": i.packs_to_buy, "pack": i.item.pack, "price": i.item.price, "shop": i.item.supplier, "url": i.item.url, "sourcing": i.sourcing, "searched": i.searched, "sources": i.sources,
        "do_not_order_before": wait, "retired": i.item.retired, "purchases": purchases,
    })
}

fn whole_part(s: &State, i: &ItemView) -> Value {
    let mut v = part(s, i);
    let orders = |fits: &dyn Fn(&&OrderView) -> bool| s.orders.iter().filter(fits).map(OrderView::title).collect::<Vec<_>>();
    let uses = s.orders.iter().filter_map(|o| Some(json!({ "order": o.title(), "quantity": o.order.parts.get(&i.item.key).or(o.order.needs.get(&i.item.key))? })));
    v["used_in"] = json!(uses.collect::<Vec<_>>());
    v["made_by"] = json!(orders(&|o| o.order.item.as_ref() == Some(&i.item.key)));
    v["maker_part_number"] = json!(i.item.mpn);
    v["note"] = json!(i.item.note);
    v["replaced_by"] = json!(i.item.replaced_by.as_ref().map(|k| name(s, k)));
    v["models"] = json!(i.models.iter().map(|m| json!({ "model": m.id.map_or(json!(m.name), |id| json!(id)), "file": m.name, "there": m.path.is_some() })).collect::<Vec<_>>());
    v
}

fn overview(s: &State, backup: &Backup) -> Value {
    let of = |status: Status| s.orders.iter().filter(move |o| o.status == status);
    let coming: Vec<_> = s
        .purchases
        .iter()
        .filter(|p| p.arrived_on.is_none())
        .map(|p| json!({ "id": p.id, "part": name(s, &p.item), "quantity": p.qty, "shop": p.supplier, "ordered_on": p.ordered_on }))
        .collect();
    json!({
        "project": s.name, "plan_commit": s.commit, "issues_at": s.tracker,
        "orders": { "waiting": of(Status::Waiting).count(), "ready": of(Status::Ready).count(), "started": of(Status::Started).count(), "done": of(Status::Done).count() },
        "ready": of(Status::Ready).map(|o| brief(s, o)).collect::<Vec<_>>(),
        "started": of(Status::Started).map(|o| brief(s, o)).collect::<Vec<_>>(),
        "on_the_way": coming, "money": s.money, "repository": crate::repo::view(s.folder.as_deref(), &s.commit, false), "parts_without_a_source": s.no_source, "problems": s.problems.iter().map(|p| &p.text).collect::<Vec<_>>(), "backup": if backup.last().state == Stand::Checking { backup.run() } else { backup.last() },
    })
}

fn issues(s: &State, only: Option<u32>) -> Value {
    let mut by: BTreeMap<u32, (Vec<&OrderView>, Vec<&ItemView>)> = BTreeMap::new();
    for o in &s.orders {
        if let Some(n) = o.order.issue {
            by.entry(n).or_default().0.push(o);
        }
    }
    for i in s.items.iter().filter(|i| !i.item.made && i.needed > 0.0) {
        if let Some(n) = i.item.issue {
            by.entry(n).or_default().1.push(i);
        }
    }
    let state = |i: &ItemView| match () {
        () if i.packs_to_buy > 0.0 => "to buy",
        () if i.arrived < i.needed => "on the way",
        () => "here",
    };
    let all = by.iter().filter(|(n, _)| only.is_none_or(|o| o == **n)).map(|(n, (orders, parts))| {
        json!({
            "issue": n, "url": url(s, Some(*n)),
            "settled": orders.iter().all(|o| o.status == Status::Done) && parts.iter().all(|i| state(i) == "here"),
            "orders": orders.iter().map(|o| json!({ "order": number(o), "name": o.order.name, "status": o.status, "done_on": o.done_on })).collect::<Vec<_>>(),
            "parts": parts.iter().map(|i| json!({ "part": i.item.name, "state": state(i) })).collect::<Vec<_>>(),
        })
    });
    json!(all.collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_backup() -> Backup {
        Backup::new(Default::default(), None, None)
    }

    fn store() -> Store {
        let mut store = Store::in_memory().unwrap();
        store.load(&crate::project().unwrap()).unwrap();
        store
    }

    fn ask(store: &mut Store, tool: &str, arguments: Value) -> Res<Value> {
        let answer = answer(store, &no_backup(), &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
        assert_eq!(answer["id"], 7);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        if answer["result"]["isError"] == true { Err(text.into()) } else { Ok(serde_json::from_str(text).unwrap()) }
    }

    #[test]
    fn it_greets_a_client_and_ignores_notices() {
        let mut s = store();
        let hello = |v: &str| json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": v } });
        assert_eq!(answer(&mut s, &no_backup(), &hello("2025-03-26")).unwrap()["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(answer(&mut s, &no_backup(), &hello("2199-01-01")).unwrap()["result"]["protocolVersion"], VERSIONS[0]);
        assert!(answer(&mut s, &no_backup(), &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        assert_eq!(answer(&mut s, &no_backup(), &json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" })).unwrap()["error"]["code"], -32601);
    }

    #[test]
    fn every_tool_on_the_list_is_there() {
        let mut s = store();
        for tool in tools().as_array().unwrap() {
            // Either it answers, or it misses an argument that the list says it needs.
            let refused = ask(&mut s, tool["name"].as_str().unwrap(), json!({})).err();
            assert_eq!(refused.is_some(), !tool["inputSchema"]["required"].as_array().unwrap().is_empty(), "{} {refused:?}", tool["name"]);
            assert!(refused.is_none_or(|e| e.contains("missing field")));
        }
        assert!(ask(&mut s, "order_everything", json!({})).is_err());
        assert!(ask(&mut s, "list_orders", json!({ "statuss": "ready" })).is_err());
    }

    #[test]
    fn an_order_is_done_step_by_step() {
        let mut s = store();
        let first = ask(&mut s, "list_orders", json!({ "status": "ready" })).unwrap()[0].clone();
        let (order, issue) = (first["order"].clone(), first["issue"].clone());
        assert!(ask(&mut s, "tick_steps", json!({ "order": order, "steps": [1] })).is_err());
        ask(&mut s, "set_order_status", json!({ "order": order, "action": "start" })).unwrap();
        assert!(ask(&mut s, "tick_steps", json!({ "order": order, "steps": [1, 99] })).is_err());
        let whole = ask(&mut s, "get_order", json!({ "order": order })).unwrap();
        assert_eq!(whole["steps"][0]["done"], false);
        let all: Vec<_> = (1..=whole["steps"].as_array().unwrap().len()).collect();
        ask(&mut s, "tick_steps", json!({ "order": order, "steps": all })).unwrap();
        for text in ["12 V, barrel plug", "Cable is 160 mm"] {
            ask(&mut s, "add_note", json!({ "order": order, "text": text })).unwrap();
        }
        let done = ask(&mut s, "set_order_status", json!({ "order": order, "action": "finish" })).unwrap();
        assert_eq!((&done["status"], &done["notes"]), (&json!("done"), &json!("12 V, barrel plug\nCable is 160 mm")));
        let of = ask(&mut s, "issues", json!({ "issue": issue })).unwrap();
        assert_eq!((of[0]["issue"].clone(), of[0]["orders"][0]["status"].clone()), (issue, json!("done")));
    }

    #[test]
    fn a_purchase_settles_its_issue_once_it_is_here() {
        let mut s = store();
        let settled = |s: &mut Store, issue: &Value| ask(s, "issues", json!({ "issue": issue })).unwrap()[0]["settled"].clone();
        let all = ask(&mut s, "issues", json!({})).unwrap();
        let one = all.as_array().unwrap().iter().find(|i| i["orders"].as_array().unwrap().is_empty() && i["parts"].as_array().unwrap().len() == 1).unwrap();
        let (issue, part) = (one["issue"].clone(), one["parts"][0]["part"].clone());
        assert_eq!(settled(&mut s, &issue), false);
        let bought = ask(&mut s, "record_purchases", json!({ "lines": [{ "part": part, "paid": 12.5 }] })).unwrap();
        assert_eq!((&bought[0]["packs_to_buy"], &bought[0]["here"]), (&json!(0.0), &json!(0.0)));
        assert_eq!(settled(&mut s, &issue), false);
        assert!(ask(&mut s, "record_purchases", json!({ "lines": [{ "part": part }] })).is_err());
        ask(&mut s, "record_arrival", json!({ "purchases": [bought[0]["purchases"][0]["id"]] })).unwrap();
        assert_eq!(settled(&mut s, &issue), true);
    }

    #[test]
    fn the_list_is_changed_after_a_preview() {
        let mut s = store();
        let part = |s: &mut Store, name: &str| ask(s, "get_part", json!({ "part": name }));
        s.by = By::Mcp;
        // Some would still have to be bought after the first pack, for a price that is known.
        let some =
            ask(&mut s, "list_parts", json!({})).unwrap().as_array().unwrap().iter().find(|p| p["packs_to_buy"].as_f64() > Some(1.0) && !p["price"].is_null()).unwrap().clone();
        let old = some["part"].as_str().unwrap().to_string();
        let order = part(&mut s, &old).unwrap()["used_in"][0]["order"].clone();
        let takes = |s: &mut Store| ask(s, "get_order", json!({ "order": order })).unwrap()["parts"].as_array().unwrap().clone();
        ask(&mut s, "record_purchases", json!({ "lines": [{ "part": old, "packs": 1, "paid": 5 }] })).unwrap();
        let changes = json!([
            { "do": "add_part", "name": "A better one", "category": "Electronics", "pack": 10, "url": "https://example.com/1" },
            { "do": "retire_part", "part": old, "replaced_by": "A better one" },
            { "do": "set_notes", "order": order, "text": "Buy the better one" },
        ]);
        let first = ask(&mut s, "change_list", json!({ "changes": changes })).unwrap();
        assert_eq!((&first["made"], first["changes"].as_array().unwrap().len()), (&json!(false), 3));
        assert_ne!(first["still_to_buy"]["before"], first["still_to_buy"]["after"]);
        assert!(part(&mut s, "A better one").is_err() && s.history().unwrap().len() == 1, "a preview changes nothing");

        assert_eq!(ask(&mut s, "change_list", json!({ "changes": changes, "preview": false })).unwrap()["made"], true);
        assert!(takes(&mut s).iter().any(|p| p["part"] == "A better one") && !takes(&mut s).iter().any(|p| p["part"] == *old));
        let was = part(&mut s, &old).unwrap();
        assert_eq!((&was["retired"], &was["replaced_by"], was["purchases"].as_array().unwrap().len()), (&json!(true), &json!("A better one"), 1));
        let listed = |s: &mut Store, show: &str| ask(s, "list_parts", json!({ "show": show })).unwrap().as_array().unwrap().iter().any(|p| p["part"] == *old);
        assert!(!listed(&mut s, "to_buy") && listed(&mut s, "retired"));
        assert_eq!(ask(&mut s, "get_order", json!({ "order": order })).unwrap()["notes"], "Buy the better one");
        assert_eq!(s.history().unwrap()[0].by, "mcp");
    }

    #[test]
    fn a_wrong_change_is_named_and_stops_the_others() {
        let mut s = store();
        let good = json!({ "do": "change_order", "order": "WO-001", "name": "Ask again" });
        for (bad, why) in [
            (json!({ "do": "change_part", "part": "mouse", "colour": "red" }), "Change 2: unknown field `colour`"),
            (json!({ "do": "burn_part", "part": "mouse" }), "Change 2: unknown variant `burn_part`"),
            (json!({ "do": "change_order", "order": "WO-002", "after": ["WO-002"] }), "wait for each other"),
            (json!({ "do": "set_order_parts", "order": "WO-013", "parts": [{ "part": "flux capacitor", "quantity": 1 }] }), "Change 2 of 2: There is no part flux capacitor."),
        ] {
            let e = ask(&mut s, "change_list", json!({ "changes": [good, bad], "preview": false })).unwrap_err();
            assert!(e.contains(why), "{e}");
        }
        assert_ne!(ask(&mut s, "get_order", json!({ "order": "WO-001" })).unwrap()["name"], "Ask again");
    }

    /// The schema is written by hand, so it could name a field that isn't there, or leave one out.
    #[test]
    fn the_schema_has_the_fields_of_each_change() {
        fn sample(of: &Value) -> Value {
            let kind = if of["type"].is_array() { &of["type"][0] } else { &of["type"] };
            match kind.as_str() {
                _ if of.get("const").is_some() => of["const"].clone(),
                Some("string") => json!("x"),
                Some("number" | "integer") => json!(1),
                Some("boolean") => json!(true),
                Some("array") => json!([sample(&of["items"])]),
                Some("object") => of["properties"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), sample(v))).collect::<serde_json::Map<_, _>>().into(),
                _ => panic!("{of}"),
            }
        }
        for one in edits::changes().as_array().unwrap() {
            let mut whole = sample(one);
            edits::read(vec![whole.clone()]).unwrap_or_else(|e| panic!("{e}: {whole}"));
            // Serde names every field it knows when it meets one that it doesn't.
            whole["nonsense"] = json!(1);
            let e = edits::read(vec![whole.clone()]).unwrap_err();
            let known = e.split("expected ").nth(1).unwrap().split('`').skip(1).step_by(2).map(String::from).collect::<std::collections::BTreeSet<_>>();
            let told = one["properties"].as_object().unwrap().keys().filter(|k| *k != "do").cloned().collect();
            assert_eq!(known, told, "{}", one["properties"]["do"]);
            let needed: serde_json::Map<_, _> = one["required"].as_array().unwrap().iter().map(|k| (k.as_str().unwrap().to_string(), whole[k.as_str().unwrap()].clone())).collect();
            edits::read(vec![needed.into()]).unwrap();
        }
    }

    #[test]
    fn a_vague_name_is_asked_back() {
        let mut s = store();
        let e = ask(&mut s, "set_price", json!({ "part": "cap screw", "price": 1.0 })).unwrap_err();
        assert!(e.starts_with("Which one: ") && e.contains("M3"), "{e}");
    }

    #[test]
    fn it_reads_the_same_list_as_the_pages_and_names_its_faults() {
        let mut s = store();
        s.db().execute("UPDATE item SET data = json_set(data, '$.name', 'My own mouse') WHERE key = 'mouse'", []).unwrap();
        s.db().execute("DELETE FROM item WHERE key = 'gpu'", []).unwrap();
        s.load(&crate::project().unwrap()).unwrap();
        let state = s.state().unwrap();
        let parts = ask(&mut s, "list_parts", json!({ "show": "all" })).unwrap();
        let keys: Vec<_> = parts.as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect();
        assert_eq!(keys, state.items.iter().filter(|i| !i.item.made).map(|i| i.item.key.as_str()).collect::<Vec<_>>());
        assert!(parts.as_array().unwrap().iter().any(|p| p["part"] == "My own mouse") && !keys.contains(&"gpu"));
        let user = state.orders.iter().find(|o| o.order.parts.contains_key("gpu")).unwrap();
        let whole = ask(&mut s, "get_order", json!({ "order": user.order.key })).unwrap();
        assert!(whole["waits_for"].as_array().unwrap().contains(&json!("gpu, which isn't in the list")), "{whole}");
        let overview = ask(&mut s, "overview", json!({})).unwrap();
        assert!(overview["problems"].as_array().unwrap().iter().all(|p| p.as_str().unwrap().contains("`gpu`")));
        assert_eq!((overview["problems"].as_array().unwrap().len(), &overview["money"]["to_spend_complete"]), (state.problems.len(), &json!(false)));
    }

    #[test]
    fn a_part_without_a_source_gets_one() {
        let mut s = store();
        let list = |s: &mut Store, show: &str| ask(s, "list_parts", json!({ "show": show })).unwrap().as_array().unwrap().clone();
        let lacking = list(&mut s, "no_source");
        assert!(!lacking.is_empty() && lacking.iter().all(|p| p["sourcing"] == "no_shop" && p["shop"] == "" && p["url"] == ""));
        assert_eq!(ask(&mut s, "overview", json!({})).unwrap()["parts_without_a_source"], lacking.len());
        let (part, name) = {
            let bare = lacking.iter().find(|p| p["price"].is_null()).unwrap();
            (bare["key"].clone(), bare["part"].clone())
        };
        let flagged = |s: &mut Store| {
            ask(s, "list_orders", json!({})).unwrap().as_array().unwrap().iter().filter(|o| o["parts_without_a_source"].as_array().unwrap().contains(&name)).count()
        };
        assert!(flagged(&mut s) > 0, "its works orders say so");

        let noted = ask(&mut s, "set_nothing_found", json!({ "part": part, "note": "Two shops" })).unwrap();
        assert_eq!((&noted["sourcing"], &noted["searched"]["note"]), (&json!("nothing_found"), &json!("Two shops")));
        assert_eq!(list(&mut s, "no_source").len(), lacking.len(), "still without one");
        let url = "https://example.com/1";
        let one = ask(&mut s, "set_source", json!({ "part": part, "shop": "One", "url": url })).unwrap();
        assert_eq!((&one["price"], &one["sourcing"], &one["shop"]), (&json!(null), &json!("found"), &json!("One")));
        assert_eq!(list(&mut s, "no_source").len(), lacking.len() - 1);
        assert_eq!(flagged(&mut s), 0);

        // Changing one keeps what isn't given; a price needs its own currency.
        let id = one["sources"][0]["id"].clone();
        let one = ask(&mut s, "set_source", json!({ "part": part, "source": id, "price": 4.2, "currency": "USD" })).unwrap();
        assert_eq!((&one["sources"][0]["url"], &one["sources"][0]["price"], &one["price"]), (&json!(url), &json!(4.2), &json!(null)));
        assert!(ask(&mut s, "set_source", json!({ "part": part, "source": id, "price": 4.0 })).unwrap_err().contains("currency"));
        assert!(ask(&mut s, "set_source", json!({ "part": part, "source": id, "currency": "EUR" })).unwrap_err().contains("currency"));
        let one = ask(&mut s, "set_source", json!({ "part": part, "source": id, "price": null })).unwrap();
        assert_eq!((&one["sources"][0]["price"], &one["shop"]), (&json!(null), &json!("One")));

        let two = ask(&mut s, "set_source", json!({ "part": part, "shop": "Two", "price": 3, "first": true })).unwrap();
        assert_eq!((&two["shop"], &two["price"], two["sources"].as_array().unwrap().len()), (&json!("Two"), &json!(3.0), 2));
        // The price of the shop that is named, or of the first.
        let both = ask(&mut s, "set_price", json!({ "part": part, "shop": "one", "price": 9 })).unwrap();
        assert_eq!((&both["price"], &both["sources"][1]["price"], &both["sources"][1]["url"]), (&json!(3.0), &json!(9.0), &json!(url)));
        let both = ask(&mut s, "set_price", json!({ "part": part, "price": 8 })).unwrap();
        assert_eq!((&both["price"], &both["shop"]), (&json!(8.0), &json!("Two")));
        let left = ask(&mut s, "remove_source", json!({ "part": part, "source": both["sources"][0]["id"] })).unwrap();
        assert_eq!((&left["shop"], &left["price"]), (&json!("One"), &json!(9.0)));
    }
}

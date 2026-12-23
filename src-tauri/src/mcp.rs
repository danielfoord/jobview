//! `jobview mcp`: lets Claude Code, or another MCP client, read and record what the app shows.
//!
//! One JSON message a line, on standard input and output: https://modelcontextprotocol.io. It uses the same
//! database and the same rules as the window, which shows a change within a second. It never talks to GitHub: it
//! says which issue everything belongs to, and the client does the rest.

use crate::backup::{Backup, Stand};
use crate::store::{Bought, By, Change, ItemView, OrderView, State, Status, Store, Wait};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

type Res<T> = Result<T, String>;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "JobView keeps the parts list, purchases and works orders of a build on this computer. \
The project's GitHub issues hold the discussion; JobView holds what has been bought, made and finished. \
To compare the two, call `issues` and set it against `gh issue list` in the project's repository: an issue is ready to close when `settled` is true. \
Several works orders and parts can share one issue. Read the issue's own acceptance criteria before proposing to close it, and ask the user first. \
Record only what the user says or an issue shows has happened: never tick a step, record a purchase or set a price on a guess. \
If the backup in `overview` is `found` and `fresh`, the database was lost: record nothing, and tell the user to open JobView and restore it. If the backup failed or has an `upload_error`, tell the user once. \
If `overview` lists `problems`, the parts list has a fault: tell the user once. \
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
    let date = json!({ "type": "string", "description": "YYYY-MM-DD. Today if left out" });
    let tool = |name: &str, description: &str, properties: Value, required: &[&str], reads: bool| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
            "annotations": { "readOnlyHint": reads, "destructiveHint": name == "remove_purchase", "openWorldHint": false },
        })
    };
    json!([
        tool(
            "overview",
            "How the build stands: orders by status, what can start now, what is in progress, deliveries on their way, the money, and the backup.",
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
            "Bought parts with quantities, prices and shops.",
            json!({ "show": { "enum": ["to_buy", "on_the_way", "here", "no_price", "all"], "description": "to_buy if left out" }, "search": { "type": "string" }, "issue": issue }),
            &[],
            true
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
            "Add a line to the user's notes on a works order: measurements, problems, changes. What is there stays.",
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
            "Set the price of a bought part, from a shop's page or as the user says. Never an estimate.",
            json!({ "part": part, "price": { "type": "number", "description": "Pounds for one pack" }, "shop": { "type": "string" }, "url": { "type": "string", "description": "The shop's page, https://" } }),
            &["part", "price"],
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
    SetOrderStatus { order: String, action: Action },
    TickSteps { order: String, steps: Vec<usize>, done: Option<bool> },
    AddNote { order: String, text: String },
    RecordPurchases { lines: Vec<Line>, date: Option<String>, arrived: Option<bool> },
    RecordArrival { purchases: Vec<i64>, date: Option<String> },
    RemovePurchase { purchase: i64 },
    SetPrice { part: String, price: f64, shop: Option<String>, url: Option<String> },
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
                    Show::NoPrice => i.packs_to_buy > 0.0 && i.item.price.is_none(),
                    Show::All => true,
                };
                let named = || [&i.item.name, &i.item.key, &i.item.supplier, &i.item.category].iter().any(|t| t.to_lowercase().contains(&search));
                !i.item.made && shown && named() && (issue.is_none() || issue == i.item.issue)
            };
            json!(s.items.iter().filter(fits).map(|i| part(&s, i)).collect::<Vec<_>>())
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
                let i = find_part(&s, &l.part)?;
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
        Call::SetPrice { part: key, price, shop, url } => {
            let i = &find_part(&s, &key)?.item;
            let (supplier, url) = (shop.unwrap_or_else(|| i.supplier.clone()), url.unwrap_or_else(|| i.url.clone()));
            let s = store.change(Change::Price { item: i.key.clone(), price: Some(price), supplier, url })?;
            part(&s, find_part(&s, &key)?)
        }
    })
}

fn day(store: &Store, given: Option<String>) -> Res<String> {
    given.map_or_else(|| store.today(), Ok)
}

fn number(o: &OrderView) -> String {
    format!("WO-{:03}", o.number)
}

fn find_order<'a>(s: &'a State, asked: &str) -> Res<&'a OrderView> {
    let digits = asked.trim().to_ascii_uppercase();
    let n: Option<i64> = digits.strip_prefix("WO-").unwrap_or(&digits).parse().ok();
    s.orders.iter().find(|o| o.order.key == asked || Some(o.number) == n).ok_or_else(|| format!("There is no works order {asked}. list_orders has them all."))
}

fn find_part<'a>(s: &'a State, asked: &str) -> Res<&'a ItemView> {
    let low = asked.trim().to_lowercase();
    let bought = || s.items.iter().filter(|i| !i.item.made);
    bought().find(|i| i.item.key == asked || i.item.name.to_lowercase() == low).ok_or_else(|| {
        let near: Vec<_> = bought().filter(|i| i.item.name.to_lowercase().contains(&low)).take(8).map(|i| i.item.name.as_str()).collect();
        if near.is_empty() { format!("There is no bought part {asked}. list_parts has them all.") } else { format!("Which one: {}?", near.join("; ")) }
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
    let parts: Vec<_> = o.order.parts.iter().chain(&o.order.needs).map(|(key, qty)| json!({ "part": name(s, key), "key": key, "quantity": qty })).collect();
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
        "packs_to_buy": i.packs_to_buy, "pack": i.item.pack, "price": i.item.price, "shop": i.item.supplier, "url": i.item.url, "do_not_order_before": wait, "purchases": purchases,
    })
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
        "on_the_way": coming, "money": s.money, "problems": s.problems.iter().map(|p| &p.text).collect::<Vec<_>>(), "backup": if backup.last().state == Stand::Checking { backup.run() } else { backup.last() },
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
}

//! `jobview mcp`: lets Claude Code, or another MCP client, read and record what the app shows.
//!
//! One JSON message a line, on standard input and output: https://modelcontextprotocol.io. It works on the same files
//! and by the same rules as the window, which shows a change within a second.

use crate::project::Kind;
use crate::project::{Bought, Change, OrderView, POUNDS, PartView, Quote, Source, State, Status, Wait, find_order, find_part};
use crate::store::{Done, Store, today};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

mod designs;
mod edits;
mod projects;

use projects::{About, Projects};

type Res<T> = Result<T, String>;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "JobView keeps the parts list, purchases and works orders of a build in a project folder of plain TOML files, which the user commits to git, often in the repository of the design it is for. `design_folder` in `overview` is where the paths of design files start. \
Each call is about one project, which `overview` names: make sure that it is the one the user means before you change anything. To work on another, give its folder or its name as `project`, in every call that is about it. \
Use these tools to change it: they check the rules, and one call changes every file that belongs to it. Editing the files by hand is possible too, and JobView says what is wrong with them, but it can't be checked before. \
Record only what the user says has happened: never tick a step, record a purchase or set a price on a guess. \
When a design changes in a way that changes what it takes, change the list with `change_list`: parts, what each works order takes, the works orders, comments and models. \
Put all that belongs together in one call. Call it with `preview` first, show the user what it says it would do, with the doubts and the money, and call it again with `preview` false only once they agree. \
Take quantities and part numbers from the design or the user, never from a guess. \
Every part and works order has `comments`, one text in Markdown: what to know about it, measurements, decisions, and links to what is discussed elsewhere. \
A made part can have a design: what it has to do, what was learned, and what was decided, each with where it comes from. Use it whenever you and the user work out a part: `start_design`, then `change_design` as you go, one fact at a time, not all at the end. \
Each answer has the phase the design is in, what is `missing` before the next one, and a `guide` to both: work on what is missing, and follow the guide, which changes with the phase. For a design that was begun earlier, ask for it with `get_design` first. A size that nobody gave or measured is an assumption or not known, never a finding. \
The works orders that make the part wait until the user has approved the newest revision of its files. Only the user can, in JobView's window: no tool does it, and never write it into the files yourself. Then the first piece is made and measured, before the rest: record how that went with `record_trial`, only as the user tells you. \
In `overview`, `uncommitted` has the project's files that aren't in git yet. Commit them only if the user asks. \
If `overview` lists `problems`, the parts list has a fault: tell the user once. If a tool says that a file can't be read, show the user the file, the line and the reason: nothing can be recorded until it is right. \
A source is a real shop or page that sells the part, never a guess. A price in another currency is kept as quoted: never convert it. Totals are in pounds and count such parts as `foreign`. \
An unknown price stays unknown, and a total is only complete if `to_spend_complete` says so. Nothing here orders anything.";

/// Answers until the client closes the connection.
/// `start`: where Claude Code was started, unless JOBVIEW_PROJECT names the project.
pub fn serve(start: Option<PathBuf>, data: PathBuf) -> Res<()> {
    let mut projects = Projects::new(start, data);
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str(&line) {
            Ok(message) => answer(&mut projects, &message),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(answer) = answer {
            writeln!(out, "{answer}").and_then(|()| out.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn answer(projects: &mut Projects, message: &Value) -> Option<Value> {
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
            let (result, note) = about(projects, params["name"].as_str().unwrap_or_default(), arguments);
            // A refusal is for the model to read, so it isn't an error of the protocol.
            let (text, refused) = match result {
                Ok(value) => (value.to_string(), false),
                Err(e) => (e, true),
            };
            let content: Vec<_> = [Some(text), note].into_iter().flatten().map(|text| json!({ "type": "text", "text": text })).collect();
            json!({ "content": content, "isError": refused })
        }
        method => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("There is no method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Makes the call in the project that it is about. Also gives what is to be said about the choice of that one.
fn about(projects: &mut Projects, name: &str, mut arguments: Value) -> (Res<Value>, Option<String>) {
    let asked = match arguments.as_object_mut().and_then(|a| a.remove("project")) {
        None | Some(Value::Null) => None,
        Some(Value::String(asked)) => Some(asked),
        Some(_) => return (Err("`project` must be a text: the project's folder, or its name.".into()), None),
    };
    match projects.of(asked.as_deref()) {
        Ok(About { guessed: true, note, .. }) if changes(name) => (Err("Nothing is changed: it isn't certain which project is meant.".into()), note),
        Ok(About { store, note, .. }) => (call(store, name, arguments), note),
        Err(e) => (Err(e), None),
    }
}

/// Whether the tool is there to change something. Also true for a preview: the user would agree to it for the wrong project.
fn changes(tool: &str) -> bool {
    tools().as_array().is_some_and(|all| all.iter().any(|t| t["name"] == tool && t["annotations"]["readOnlyHint"] == false))
}

fn tools() -> Value {
    let project = json!({ "type": "string", "description": "The project's folder, or its name in JobView. If left out, the one where Claude Code was started. If there is none, a change needs this, from the user: never pick one for them" });
    let order = json!({ "type": "string", "description": "Its number, such as WO-031, or its key" });
    let part = json!({ "type": "string", "description": "Its key, or its full name" });
    let currency = json!({ "type": "string", "description": "Three letters, such as USD, as the shop quotes it. Pounds if left out" });
    let date = json!({ "type": "string", "description": "YYYY-MM-DD. Today if left out" });
    let tool = |name: &str, description: &str, mut properties: Value, required: &[&str], reads: bool| {
        properties["project"] = project.clone();
        json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
            "annotations": { "readOnlyHint": reads, "destructiveHint": name.starts_with("remove_") || name.starts_with("change_"), "openWorldHint": false },
        })
    };
    json!([
        tool(
            "overview",
            "How the build stands: orders by status, what can start now, what is in progress, deliveries on their way, the money and the files that aren't committed to git.",
            json!({}),
            &[],
            true
        ),
        tool(
            "list_orders",
            "Works orders in the order they are done, with what each waits for.",
            json!({ "status": { "enum": ["waiting", "ready", "started", "done"] }, "stage": { "type": "string" }, "kind": { "enum": ["decide", "design", "print", "solder", "assemble", "check"] } }),
            &[],
            true
        ),
        tool(
            "get_order",
            "One works order in full: numbered steps and which are ticked, parts and what is missing, comments, and what it opens the way to.",
            json!({ "order": order }),
            &["order"],
            true
        ),
        tool(
            "list_parts",
            "Bought parts with quantities, prices and shops. `sourcing` says how far each is from being found: `found`, `no_link` (a shop only), `no_shop` or `nothing_found`. `sources` has every shop; the first is the one it is bought from. `price` is in pounds, so null if that one quotes another currency.",
            json!({ "show": { "enum": ["to_buy", "on_the_way", "here", "no_price", "no_source", "retired", "all"], "description": "to_buy if left out. Only retired and all have those that are retired. no_source: still to buy, without a shop or a link" }, "search": { "type": "string" } }),
            &[],
            true
        ),
        tool("get_part", "One part, bought or made, in full: what takes it, its comments, model files, price and purchases.", json!({ "part": part }), &["part"], true),
        tool(
            "change_list",
            "Change the list itself: add, change, replace or retire parts, say what a works order takes, add, change or remove works orders, change comments, and give parts 3D models. \
             The changes are made in order, all of them or none if one is refused, so a later one can name what an earlier one added. \
             It gives what each does in words, what is doubtful about the result, and the money before and after. The user can go back with git once the state before it is committed.",
            json!({
                "changes": { "type": "array", "minItems": 1, "items": { "oneOf": edits::changes() } },
                "preview": { "type": "boolean", "description": "true, also if left out: only tells what would happen. false makes the changes: only after the user has agreed to the preview" },
            }),
            &["changes"],
            false
        ),
        tool(
            "get_design",
            "The design of a made part: its phase, what is missing before the next one, the guide for it, and its requirements, findings, decisions and revisions.",
            json!({ "part": part }),
            &["part"],
            true
        ),
        tool(
            "start_design",
            "Begin the design of a part that is made. If the part isn't in the list yet, add it first with change_list.",
            json!({ "part": part }),
            &["part"],
            false
        ),
        tool(
            "change_design",
            "Record what a design is based on: requirements, findings and decisions, add revisions of its files, and say how their tests went. The changes are made in order, all of them or none if one is refused. New ones are numbered R1, F1, D1 and so on. It gives what each did, how the design stands, and the guide for what comes next.",
            json!({ "part": part, "changes": { "type": "array", "minItems": 1, "items": { "oneOf": designs::changes() } } }),
            &["part", "changes"],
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
    ListOrders { status: Option<Status>, stage: Option<String>, kind: Option<Kind> },
    GetOrder { order: String },
    ListParts { show: Option<Show>, search: Option<String> },
    GetPart { part: String },
    ChangeList { changes: Vec<Value>, preview: Option<bool> },
    GetDesign { part: String },
    StartDesign { part: String },
    ChangeDesign { part: String, changes: Vec<Value> },
    SetOrderStatus { order: String, action: Action },
    TickSteps { order: String, steps: Vec<usize>, done: Option<bool> },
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

fn call(store: &mut Store, name: &str, mut arguments: Value) -> Res<Value> {
    arguments.as_object_mut().ok_or("The arguments must be an object.")?.insert("tool".into(), name.into());
    let call: Call = serde_json::from_value(arguments).map_err(|e| e.to_string())?;
    let s = store.state()?;
    Ok(match call {
        Call::Overview {} => overview(&s),
        Call::ListOrders { status, stage, kind } => {
            let fits = |o: &&OrderView| {
                status.is_none_or(|x| x == o.status) && kind.is_none_or(|k| o.order.kind == Some(k)) && stage.as_ref().is_none_or(|x| x.eq_ignore_ascii_case(&o.order.stage))
            };
            json!(s.orders.iter().filter(fits).map(|o| brief(&s, o)).collect::<Vec<_>>())
        }
        Call::GetOrder { order } => whole(&s, find_order(&s, &order)?),
        Call::ListParts { show, search } => {
            let show = show.unwrap_or_default();
            let search = search.unwrap_or_default().to_lowercase();
            let fits = |i: &&PartView| {
                let shown = match show {
                    Show::ToBuy => i.packs_to_buy > 0.0,
                    Show::OnTheWay => i.bought > i.arrived,
                    Show::Here => i.arrived > 0.0,
                    Show::Retired => i.part.retired,
                    Show::NoPrice => i.packs_to_buy > 0.0 && i.price.is_none() && !i.is_foreign(),
                    Show::NoSource => i.no_source,
                    Show::All => true,
                };
                let named = || [&i.part.name, &i.part.key, &i.shop, &i.part.category].iter().any(|t| t.to_lowercase().contains(&search));
                !i.part.made && shown && named()
            };
            json!(s.parts.iter().filter(fits).map(|i| part(&s, i)).collect::<Vec<_>>())
        }
        Call::GetPart { part } => whole_part(&s, find_part(&s, &part, "part", |_| true)?),
        Call::ChangeList { changes, preview } => {
            let preview = preview.unwrap_or(true);
            let done = store.make(Change::Edit { edits: edits::read(changes)? }, preview)?;
            changed(&s, &done, preview)
        }
        Call::GetDesign { part } => designs::whole(&s, &find_part(&s, &part, "part", |_| true)?.part.key, store.rules())?,
        Call::StartDesign { part } => {
            let part = find_part(&s, &part, "part", |_| true)?.part.key.clone();
            designs::whole(&store.change(Change::StartDesign { part: part.clone() })?, &part, store.rules())?
        }
        Call::ChangeDesign { part, changes } => {
            let part = find_part(&s, &part, "part", |_| true)?.part.key.clone();
            let done = store.make(Change::Design { part: part.clone(), changes: edits::read(changes)? }, false)?;
            let mut v = designs::whole(&done.state, &part, store.rules())?;
            v["changes"] = json!(done.says);
            v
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
            let texts = steps
                .iter()
                .map(|n| n.checked_sub(1).and_then(|n| o.order.steps.get(n)).map(|s| s.text.clone()).ok_or(format!("There is no step {n}.")))
                .collect::<Res<Vec<_>>>()?;
            for step in texts {
                store.change(Change::Step { order: o.order.key.clone(), step, done: done.unwrap_or(true) })?;
            }
            let s = store.state()?;
            whole(&s, find_order(&s, &order)?)
        }
        Call::RecordPurchases { lines, date, arrived } => {
            let mut bought = Vec::new();
            for l in lines {
                let i = bought_part(&s, &l.part)?;
                let packs = l.packs.unwrap_or(i.packs_to_buy);
                if packs <= 0.0 {
                    return Err(format!("Nothing is left to buy of {}. Say how many packs were bought.", i.part.name));
                }
                bought.push(Bought { part: i.part.key.clone(), packs, paid: l.paid, shop: l.shop.unwrap_or_else(|| i.shop.clone()) });
            }
            let keys: Vec<_> = bought.iter().map(|b| b.part.clone()).collect();
            let s = store.change(Change::Buy { lines: bought, date: date.unwrap_or_else(today), arrived: arrived.unwrap_or(false) })?;
            json!(s.parts.iter().filter(|i| keys.contains(&i.part.key)).map(|i| part(&s, i)).collect::<Vec<_>>())
        }
        Call::RecordArrival { purchases, date } => {
            let keys: Vec<_> = s.purchases.iter().filter(|p| purchases.contains(&p.id)).map(|p| p.part.clone()).collect();
            let s = store.change(Change::Arrive { ids: purchases, date: date.unwrap_or_else(today) })?;
            json!(s.parts.iter().filter(|i| keys.contains(&i.part.key)).map(|i| part(&s, i)).collect::<Vec<_>>())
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
            let s = store.change(Change::Source { part: i.part.key.clone(), id: of.map(|x| x.id), quote, first: false })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::SetSource(SetSource { part: key, source, shop, url, price, currency, first }) => {
            let i = bought_part(&s, &key)?;
            let old = source.map(|id| i.sources.iter().find(|x| x.id == id).ok_or(format!("{} has no source {id}. list_parts has them.", i.part.name))).transpose()?;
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
            let s = store.change(Change::Source { part: i.part.key.clone(), id: source, quote, first: first.unwrap_or(false) })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::RemoveSource { part: key, source } => {
            let s = store.change(Change::RemoveSource { part: bought_part(&s, &key)?.part.key.clone(), id: source })?;
            part(&s, bought_part(&s, &key)?)
        }
        Call::SetNothingFound { part: key, note, searched } => {
            let note = searched.unwrap_or(true).then(|| note.unwrap_or_default());
            let s = store.change(Change::Searched { part: bought_part(&s, &key)?.part.key.clone(), note })?;
            part(&s, bought_part(&s, &key)?)
        }
    })
}

fn number(o: &OrderView) -> String {
    format!("WO-{:03}", o.number)
}

fn bought_part<'a>(s: &'a State, asked: &str) -> Res<&'a PartView> {
    find_part(s, asked, "bought part", |i| !i.part.made)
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
    s.parts.iter().find(|i| i.part.key == key).map_or(key, |i| &i.part.name).into()
}

fn brief(s: &State, o: &OrderView) -> Value {
    let waits: Vec<_> = o.waits.iter().map(|w| wait(s, w)).collect();
    json!({
        "order": number(o), "key": o.order.key, "name": o.order.name, "stage": o.order.stage, "kind": o.order.kind, "status": o.status,
        "steps_done": format!("{} of {}", o.order.steps.iter().filter(|s| s.done).count(), o.order.steps.len()), "waits_for": waits,
        "parts_without_a_source": o.no_source.iter().map(|k| name(s, k)).collect::<Vec<_>>(),
    })
}

fn wait(s: &State, w: &Wait) -> String {
    match w {
        Wait::Order { order } => s.orders.iter().find(|o| o.order.key == *order).map_or(order.clone(), |o| format!("{} {}", number(o), o.order.name)),
        Wait::Part { part, short, coming } if *coming > 0.0 => format!("{short} of {}, {coming} on the way", name(s, part)),
        Wait::Part { part, short, .. } => format!("{short} of {}", name(s, part)),
        Wait::Hold { text } => text.clone(),
        Wait::Design { part } => format!("the design of {}, until the user has approved it", name(s, part)),
        Wait::Trial { part } => format!("the trial piece of {}, which another works order makes first", name(s, part)),
        Wait::Missing { key } => format!("{key}, which isn't in the list"),
    }
}

fn whole(s: &State, o: &OrderView) -> Value {
    let mut v = brief(s, o);
    let steps: Vec<_> = o.order.steps.iter().enumerate().map(|(n, s)| json!({ "step": n + 1, "text": s.text, "done": s.done })).collect();
    let takes = |(key, quantity): (&String, &f64), used_up: bool| json!({ "part": name(s, key), "key": key, "quantity": quantity, "used_up": used_up });
    let parts: Vec<_> = o.order.parts.iter().map(|p| takes(p, true)).chain(o.order.needs.iter().map(|p| takes(p, false))).collect();
    let next: Vec<_> = s
        .orders
        .iter()
        .filter(|l| l.order.after.contains(&o.order.key) || o.order.makes.as_ref().is_some_and(|i| l.order.parts.contains_key(i)))
        .map(|l| format!("{} {}", number(l), l.order.name))
        .collect();
    v["steps"] = json!(steps);
    v["parts"] = json!(parts);
    v["opens_the_way_to"] = json!(next);
    v["comments"] = json!(o.order.comments);
    v["hold"] = json!(o.order.hold);
    v["after"] = json!(o.order.after.iter().map(|a| s.orders.iter().find(|x| x.order.key == *a).map_or(a.clone(), OrderView::title)).collect::<Vec<_>>());
    v["makes"] = json!(o.order.makes.as_ref().map(|i| json!({ "part": name(s, i), "quantity": o.order.quantity })));
    v["file"] = json!(o.order.file);
    v["problems"] = json!(s.problems.iter().filter(|p| p.order.as_ref() == Some(&o.order.key)).map(|p| &p.text).collect::<Vec<_>>());
    v["started_on"] = json!(o.order.started_on);
    v["done_on"] = json!(o.order.done_on);
    v
}

fn part(s: &State, i: &PartView) -> Value {
    let purchases: Vec<_> = s
        .purchases
        .iter()
        .filter(|p| p.part == i.part.key)
        .map(|p| json!({ "id": p.id, "quantity": p.quantity, "paid": p.paid, "shop": p.shop, "ordered_on": p.ordered_on, "arrived_on": p.arrived_on }))
        .collect();
    let wait = i.part.do_not_order_before.as_ref().filter(|_| !i.released && i.packs_to_buy > 0.0).and_then(|g| s.orders.iter().find(|o| o.order.key == *g)).map(number);
    json!({
        "part": i.part.name, "key": i.part.key, "category": i.part.category, "unit": i.part.unit, "needed": i.needed, "here": i.arrived, "on_the_way": i.bought - i.arrived,
        "packs_to_buy": i.packs_to_buy, "pack": i.part.pack, "price": i.price, "shop": i.shop, "url": i.url, "sourcing": i.sourcing, "searched": i.searched, "sources": i.sources,
        "do_not_order_before": wait, "retired": i.part.retired, "purchases": purchases,
    })
}

fn whole_part(s: &State, i: &PartView) -> Value {
    let mut v = part(s, i);
    let orders = |fits: &dyn Fn(&&OrderView) -> bool| s.orders.iter().filter(fits).map(OrderView::title).collect::<Vec<_>>();
    let uses = s.orders.iter().filter_map(|o| Some(json!({ "order": o.title(), "quantity": o.order.parts.get(&i.part.key).or(o.order.needs.get(&i.part.key))? })));
    v["used_in"] = json!(uses.collect::<Vec<_>>());
    v["made_by"] = json!(orders(&|o| o.order.makes.as_ref() == Some(&i.part.key)));
    v["maker_part_number"] = json!(i.part.mpn);
    v["comments"] = json!(i.part.comments);
    v["design"] = json!(designs::of(s, &i.part.key).map(|d| designs::brief(s, d)));
    v["material"] = json!(i.part.material);
    v["bare_board"] = json!(i.part.bare_board);
    v["fits"] = json!(i.part.fits);
    v["on_the_board"] = json!(i.on_board.as_ref().map(|all| all
        .iter()
        .map(|b| json!({ "references": b.references, "value": b.value, "footprint": b.footprint, "maker_part_number": b.mpn, "part": match &b.parts[..] { [] => json!(null), [one] => json!(name(s, one)), all => json!(all.iter().map(|k| name(s, k)).collect::<Vec<_>>()) } }))
        .collect::<Vec<_>>()));
    v["problems"] = json!(s.problems.iter().filter(|p| p.part.as_ref() == Some(&i.part.key)).map(|p| &p.text).collect::<Vec<_>>());
    v["replaced_by"] = json!(i.part.replaced_by.as_ref().map(|k| name(s, k)));
    v["models"] = json!(
        i.models.iter().map(|m| json!({ "model": m.id.map_or(json!(m.name), |id| json!(id)), "file": m.name, "is": if m.id.is_some() { "copy in the project" } else { "link to the design" }, "names": m.parts, "there": m.path.is_some(), "board": m.board })).collect::<Vec<_>>()
    );
    v
}

fn overview(s: &State) -> Value {
    let of = |status: Status| s.orders.iter().filter(move |o| o.status == status);
    let coming: Vec<_> = s
        .purchases
        .iter()
        .filter(|p| p.arrived_on.is_none())
        .map(|p| json!({ "id": p.id, "part": name(s, &p.part), "quantity": p.quantity, "shop": p.shop, "ordered_on": p.ordered_on }))
        .collect();
    let git = crate::git::view(Path::new(&s.project));
    json!({
        "project": s.name, "folder": s.project, "design_folder": s.design, "printer": s.printer,
        "orders": { "waiting": of(Status::Waiting).count(), "ready": of(Status::Ready).count(), "started": of(Status::Started).count(), "done": of(Status::Done).count() },
        "ready": of(Status::Ready).map(|o| brief(s, o)).collect::<Vec<_>>(),
        "started": of(Status::Started).map(|o| brief(s, o)).collect::<Vec<_>>(),
        "designs": s.designs.iter().map(|d| designs::brief(s, d)).collect::<Vec<_>>(),
        "on_the_way": coming, "money": s.money, "uncommitted": git.changed, "unpushed_commits": git.unpushed, "parts_without_a_source": s.no_source, "problems": s.problems.iter().map(|p| &p.text).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::project::{DesignEdit, Edit};
    use crate::store::tests::{Kept, observatory};

    fn store() -> Kept {
        observatory()
    }

    /// As for Claude Code in the project's folder.
    fn projects(store: &Kept) -> Projects {
        Projects::new(Some(store.path().into()), store.path().with_file_name("data"))
    }

    fn ask(store: &mut Kept, tool: &str, arguments: Value) -> Res<Value> {
        let answer = answer(&mut projects(store), &json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })).unwrap();
        assert_eq!(answer["id"], 7);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        if answer["result"]["isError"] == true { Err(text.into()) } else { Ok(serde_json::from_str(text).unwrap()) }
    }

    #[test]
    fn it_greets_a_client_and_ignores_notices() {
        let kept = store();
        let mut s = projects(&kept);
        let hello = |v: &str| json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": v } });
        assert_eq!(answer(&mut s, &hello("2025-03-26")).unwrap()["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(answer(&mut s, &hello("2199-01-01")).unwrap()["result"]["protocolVersion"], VERSIONS[0]);
        assert!(answer(&mut s, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        assert_eq!(answer(&mut s, &json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" })).unwrap()["error"]["code"], -32601);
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
    fn a_guessed_project_is_only_read() {
        let kept = store();
        let data = kept.path().with_file_name("data");
        crate::settings::Settings::change(&data, |s| s.open(kept.path().into(), "Observatory".into())).unwrap();
        // Outside the repository that the project is in.
        let start = std::env::temp_dir();
        let before = kept.version();
        for tool in tools().as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let mut all = Projects::new(Some(start.clone()), data.clone());
            let mut refused = |arguments: Value| about(&mut all, name, arguments).0.err().is_some_and(|e| e.contains("which project"));
            assert_eq!(refused(json!({})), tool["annotations"]["readOnlyHint"] == false, "{name}");
            assert!(!refused(json!({ "project": "Observatory" })), "{name}");
        }
        assert_eq!(kept.version(), before);
    }

    #[test]
    fn an_order_is_done_step_by_step() {
        let mut s = store();
        let first = ask(&mut s, "list_orders", json!({ "status": "ready" })).unwrap()[0].clone();
        let order = first["order"].clone();
        assert!(ask(&mut s, "tick_steps", json!({ "order": order, "steps": [1] })).is_err());
        ask(&mut s, "set_order_status", json!({ "order": order, "action": "start" })).unwrap();
        assert!(ask(&mut s, "tick_steps", json!({ "order": order, "steps": [1, 99] })).is_err());
        let whole = ask(&mut s, "get_order", json!({ "order": order })).unwrap();
        assert_eq!(whole["steps"][0]["done"], false);
        let all: Vec<_> = (1..=whole["steps"].as_array().unwrap().len()).collect();
        ask(&mut s, "tick_steps", json!({ "order": order, "steps": all })).unwrap();
        for text in ["12 V, barrel plug", "Cable is **160 mm**"] {
            let change = json!([{ "do": "set_comments", "order": order, "text": text, "add": true }]);
            ask(&mut s, "change_list", json!({ "changes": change, "preview": false })).unwrap();
        }
        let done = ask(&mut s, "set_order_status", json!({ "order": order, "action": "finish" })).unwrap();
        assert_eq!(done["status"], "done");
        assert!(done["comments"].as_str().unwrap().ends_with("12 V, barrel plug\n\nCable is **160 mm**"), "{}", done["comments"]);
    }

    #[test]
    fn a_purchase_is_here_once_it_has_arrived() {
        let mut s = store();
        let one = ask(&mut s, "list_parts", json!({})).unwrap()[0]["part"].clone();
        let bought = ask(&mut s, "record_purchases", json!({ "lines": [{ "part": one, "paid": 12.5 }] })).unwrap();
        assert_eq!((&bought[0]["packs_to_buy"], &bought[0]["here"]), (&json!(0.0), &json!(0.0)));
        assert!(ask(&mut s, "record_purchases", json!({ "lines": [{ "part": one }] })).is_err());
        let here = ask(&mut s, "record_arrival", json!({ "purchases": [bought[0]["purchases"][0]["id"]] })).unwrap();
        assert_eq!((&here[0]["here"], &here[0]["on_the_way"]), (&bought[0]["on_the_way"], &json!(0.0)));
    }

    #[test]
    fn the_list_is_changed_after_a_preview() {
        let mut s = store();
        let part = |s: &mut Kept, name: &str| ask(s, "get_part", json!({ "part": name }));
        // Some would still have to be bought after the first pack, for a price that is known.
        let some =
            ask(&mut s, "list_parts", json!({})).unwrap().as_array().unwrap().iter().find(|p| p["packs_to_buy"].as_f64() > Some(1.0) && !p["price"].is_null()).unwrap().clone();
        let old = some["part"].as_str().unwrap().to_string();
        let order = part(&mut s, &old).unwrap()["used_in"][0]["order"].clone();
        let takes = |s: &mut Kept| ask(s, "get_order", json!({ "order": order })).unwrap()["parts"].as_array().unwrap().clone();
        ask(&mut s, "record_purchases", json!({ "lines": [{ "part": old, "packs": 1, "paid": 5 }] })).unwrap();
        let changes = json!([
            { "do": "add_part", "name": "A better one", "category": "Electronics", "pack": 10, "url": "https://example.com/1" },
            { "do": "retire_part", "part": old, "replaced_by": "A better one" },
            { "do": "set_comments", "order": order, "text": "Buy the better one" },
        ]);
        let first = ask(&mut s, "change_list", json!({ "changes": changes })).unwrap();
        assert_eq!((&first["made"], first["changes"].as_array().unwrap().len()), (&json!(false), 3));
        assert_ne!(first["still_to_buy"]["before"], first["still_to_buy"]["after"]);
        assert!(part(&mut s, "A better one").is_err(), "a preview changes nothing");

        assert_eq!(ask(&mut s, "change_list", json!({ "changes": changes, "preview": false })).unwrap()["made"], true);
        assert!(takes(&mut s).iter().any(|p| p["part"] == "A better one") && !takes(&mut s).iter().any(|p| p["part"] == *old));
        let was = part(&mut s, &old).unwrap();
        assert_eq!((&was["retired"], &was["replaced_by"], was["purchases"].as_array().unwrap().len()), (&json!(true), &json!("A better one"), 1));
        let listed = |s: &mut Kept, show: &str| ask(s, "list_parts", json!({ "show": show })).unwrap().as_array().unwrap().iter().any(|p| p["part"] == *old);
        assert!(!listed(&mut s, "to_buy") && listed(&mut s, "retired"));
        assert_eq!(ask(&mut s, "get_order", json!({ "order": order })).unwrap()["comments"], "Buy the better one");
    }

    #[test]
    fn orders_are_listed_by_their_kind() {
        let mut s = store();
        let names = |s: &mut Kept, kind: &str| {
            let all = ask(s, "list_orders", json!({ "kind": kind })).unwrap();
            assert!(all.as_array().unwrap().iter().all(|o| o["kind"] == kind));
            all.as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(names(&mut s, "print"), ["Faces, two", "Knobs, 1 of 2", "Knobs, 2 of 2"]);
        assert!(ask(&mut s, "get_order", json!({ "order": "Frame of the desk" })).unwrap()["kind"].is_null());
        let change = json!([{ "do": "change_order", "order": "Shelf for the camera", "kind": "print" }]);
        ask(&mut s, "change_list", json!({ "changes": change, "preview": false })).unwrap();
        assert!(names(&mut s, "print").contains(&"Shelf for the camera".to_string()));
        assert!(ask(&mut s, "list_orders", json!({ "kind": "saw" })).is_err());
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

    /// From nothing to where no question is open, as Claude does it.
    #[test]
    fn a_design_goes_through_its_phases() {
        let mut s = store();
        let part = "A lit button";
        ask(&mut s, "change_list", json!({ "changes": [{ "do": "add_part", "name": part, "category": "Panels", "made": true }], "preview": false })).unwrap();
        assert!(ask(&mut s, "get_design", json!({ "part": part })).unwrap_err().contains("start_design"));
        assert!(ask(&mut s, "start_design", json!({ "part": "mouse" })).unwrap_err().contains("is bought"));
        let stands = |v: &Value| (v["phase"].as_str().unwrap().to_string(), v["missing"].as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect::<Vec<_>>());
        let mut change = |changes: Value| ask(&mut s, "change_design", json!({ "part": part, "changes": changes }));
        assert!(change(json!([{ "do": "add_requirement", "text": "It lights" }])).unwrap_err().contains("no design yet"));

        assert_eq!(stands(&ask(&mut s, "start_design", json!({ "part": part })).unwrap()).0, "requirements");
        let mut change = |changes: Value| ask(&mut s, "change_design", json!({ "part": part, "changes": changes }));
        let v = change(
            json!([{ "do": "add_requirement", "text": "The cap is 15 mm wide", "source": "the user" }, { "do": "add_requirement", "text": "It is as bright as the others" }]),
        )
        .unwrap();
        assert_eq!(v["changes"], json!(["R1 added: The cap is 15 mm wide, from the user", "R2 added: It is as bright as the others, an assumption"]));
        assert_eq!((stands(&v).0.as_str(), &v["assumptions"]), ("research", &json!(["R2"])));

        let v = change(json!([{ "do": "add_finding", "question": "What hole does the switch need?" }, { "do": "add_finding", "question": "How hot does the lamp get?" }])).unwrap();
        assert_eq!(stands(&v), ("research".into(), vec!["F1 What hole does the switch need? No answer yet".into(), "F2 How hot does the lamp get? No answer yet".into()]));
        let v = change(json!([
            { "do": "change_finding", "finding": "F1", "answer": "14 mm", "source": "its drawing" },
            { "do": "change_finding", "finding": "F2", "not_known": true },
            { "do": "add_decision", "question": "One gap or three?", "options": [{ "name": "One gap", "about": "Easier to print" }, { "name": "Three" }] },
        ]))
        .unwrap();
        assert_eq!(v["to_settle"], json!(["D1"]));
        assert_eq!((stands(&v), &v["not_known"]), (("decisions".into(), vec!["D1 One gap or three? Nothing chosen yet".into()]), &json!(["F2"])));
        let v = change(json!([{ "do": "decide", "decision": "D1", "chosen": "one gap", "why": "It prints flat. The user chose." }])).unwrap();
        assert_eq!((stands(&v).0.as_str(), &v["decisions"][0]["chosen"]), ("model", &json!("One gap")));
        assert!(v["guide"].as_str().unwrap().starts_with("# Model\n"));

        let there = ask(&mut s, "overview", json!({})).unwrap()["designs"].clone();
        assert_eq!((&there[0]["part"], &there[0]["phase"], &there[0]["assumptions"]), (&json!(part), &json!("model"), &json!(1)));
        assert_eq!(ask(&mut s, "get_part", json!({ "part": part })).unwrap()["design"]["phase"], "model");
    }

    /// Rule 13: only the user approves or sends back a revision, in the window.
    #[test]
    fn no_tool_approves_a_revision() {
        let mut s = store();
        ask(&mut s, "change_list", json!({ "changes": [{ "do": "add_part", "name": "Lamp", "category": "Panels", "made": true }], "preview": false })).unwrap();
        ask(&mut s, "start_design", json!({ "part": "lamp" })).unwrap();
        let review = json!({ "do": "review", "part": "lamp", "revision": 1, "approved": true });
        assert!(serde_json::from_value::<Change>(review.clone()).is_ok(), "as the window sends it");
        for (tool, arguments) in [
            ("change_design", json!({ "part": "lamp", "changes": [review] })),
            ("change_design", json!({ "part": "lamp", "changes": [{ "do": "add_revision", "what": "x", "files": ["a.step"], "verdict": "approved" }] })),
            ("change_list", json!({ "changes": [review], "preview": false })),
            ("review", json!({ "part": "lamp", "revision": 1, "approved": true })),
        ] {
            let e = ask(&mut s, tool, arguments).unwrap_err();
            assert!(e.contains("unknown"), "{tool}: {e}");
        }
        // And none takes such a thing, whatever it is called.
        let taken = |v: &Value| v["inputSchema"].to_string();
        for tool in tools().as_array().unwrap() {
            assert!(!taken(tool).contains("\"approved\"") && !taken(tool).contains("\"verdict\""), "{}", tool["name"]);
        }
    }

    /// A guide that names a tool or a change which isn't there would lead Claude astray.
    #[test]
    fn the_guides_name_what_is_there() {
        let mut there: Vec<String> = tools().as_array().unwrap().iter().map(|t| t["name"].to_string()).collect();
        for all in [edits::changes(), designs::changes()] {
            for change in all.as_array().unwrap() {
                there.push(change["properties"]["do"]["const"].to_string());
                there.extend(change["properties"].as_object().unwrap().keys().map(|k| json!(k).to_string()));
            }
        }
        // What an answer has, and values.
        there.extend(
            ["design_folder", "missing", "checks", "preview", "assumed", "print", "solder", "assemble", "MPN", "not_known", "failed", "skipped"].map(|k| json!(k).to_string()),
        );
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/guide");
        let guides: Vec<_> = std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "md")).collect();
        assert_eq!(guides.len(), 12);
        for file in guides {
            let text = std::fs::read_to_string(&file).unwrap();
            for name in text.split('`').skip(1).step_by(2) {
                assert!(there.contains(&json!(name).to_string()), "{}: {name}", file.display());
            }
        }
    }

    /// The schema is written by hand, so it could name a field that isn't there, or leave one out.
    #[test]
    fn the_schema_has_the_fields_of_each_change() {
        fn sample(of: &Value) -> Value {
            let kind = if of["type"].is_array() { &of["type"][0] } else { &of["type"] };
            match kind.as_str() {
                _ if of.get("const").is_some() => of["const"].clone(),
                _ if of.get("enum").is_some() => of["enum"][0].clone(),
                Some("string") => json!("x"),
                Some("number" | "integer") => json!(1),
                Some("boolean") => json!(true),
                Some("array") => vec![sample(&of["items"]); of["maxItems"].as_u64().unwrap_or(1) as usize].into(),
                Some("object") => of["properties"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), sample(v))).collect::<serde_json::Map<_, _>>().into(),
                _ => panic!("{of}"),
            }
        }
        type Read = fn(Vec<Value>) -> Res<()>;
        let list: Read = |v| edits::read::<Edit>(v).map(drop);
        let design: Read = |v| edits::read::<DesignEdit>(v).map(drop);
        let all = [(edits::changes(), list), (designs::changes(), design)];
        for (one, read) in all.iter().flat_map(|(all, read)| all.as_array().unwrap().iter().map(move |one| (one, read))) {
            let mut whole = sample(one);
            read(vec![whole.clone()]).unwrap_or_else(|e| panic!("{e}: {whole}"));
            // Serde names every field it knows when it meets one that it doesn't.
            whole["nonsense"] = json!(1);
            let e = read(vec![whole.clone()]).unwrap_err();
            let known = e.split("expected ").nth(1).unwrap_or_default().split('`').skip(1).step_by(2).map(String::from).collect::<std::collections::BTreeSet<_>>();
            let told = one["properties"].as_object().unwrap().keys().filter(|k| *k != "do").cloned().collect();
            assert_eq!(known, told, "{}", one["properties"]["do"]);
            let needed: serde_json::Map<_, _> = one["required"].as_array().unwrap().iter().map(|k| (k.as_str().unwrap().to_string(), whole[k.as_str().unwrap()].clone())).collect();
            read(vec![needed.into()]).unwrap();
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
        // By hand, in an editor.
        let file = s.path().join("parts.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let mut parts: toml::Table = toml::from_str(&text).unwrap();
        let all = parts["parts"].as_array_mut().unwrap();
        all.retain(|p| p["key"].as_str() != Some("gpu"));
        all.iter_mut().find(|p| p["key"].as_str() == Some("mouse")).unwrap()["name"] = "My own mouse".into();
        std::fs::write(&file, toml::to_string(&parts).unwrap()).unwrap();
        let state = s.state().unwrap();
        let parts = ask(&mut s, "list_parts", json!({ "show": "all" })).unwrap();
        let keys: Vec<_> = parts.as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect();
        assert_eq!(keys, state.parts.iter().filter(|i| !i.part.made).map(|i| i.part.key.as_str()).collect::<Vec<_>>());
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
        let list = |s: &mut Kept, show: &str| ask(s, "list_parts", json!({ "show": show })).unwrap().as_array().unwrap().clone();
        let lacking = list(&mut s, "no_source");
        assert!(!lacking.is_empty() && lacking.iter().all(|p| p["sourcing"] == "no_shop" && p["shop"] == "" && p["url"] == ""));
        assert_eq!(ask(&mut s, "overview", json!({})).unwrap()["parts_without_a_source"], lacking.len());
        let (part, name) = {
            let bare = lacking.iter().find(|p| p["price"].is_null()).unwrap();
            (bare["key"].clone(), bare["part"].clone())
        };
        let flagged =
            |s: &mut Kept| ask(s, "list_orders", json!({})).unwrap().as_array().unwrap().iter().filter(|o| o["parts_without_a_source"].as_array().unwrap().contains(&name)).count();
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
        assert!(ask(&mut s, "set_source", json!({ "part": part, "source": id, "price": 4.0 })).is_err(), "it isn't what it was");
        let id = one["sources"][0]["id"].clone();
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

import * as api from "./api.ts";
import { Html, type Value, amount, day, html, money, orderNumber, plural, readMoney, today } from "./format.ts";
import { themeButton } from "./theme.ts";
import { after, fillThumbs } from "./thumbs.ts";
import type { Change, Item, Order, State, Status } from "./types.ts";
import { Viewer } from "./viewer.ts";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const [nav, main, detail, message, basketBar] = [$("nav"), $("main"), $("detail"), $("message"), $("basket")];
const record = $<HTMLDialogElement>("record");

let state!: State;
let items = new Map<string, Item>();
let orders = new Map<string, Order>();
let page = "next";
/** The works order that fills the page, over the list it was opened from. */
let openOrder: string | null = null;
/** Where the list was scrolled to. */
let listTop = 0;
/** The part in the panel at the side. */
let selected: string | null = null;
let search = "";
const filter: Record<string, string> = { orders: "all", buying: "buy" };
const open = new Set<string>();
/** Closed by hand during a search, which opens everything it finds. */
const shut = new Set<string>();
let byShop = false;
/** Ticked to be recorded as bought together. */
const basket = new Set<string>();
/** Which of its model files each part shows. */
const chosen = new Map<string, number>();
/** Asked once whether to remove this model file. */
let removing: number | null = null;

const PAGES: [string, string][] = [["next", "What's next"], ["orders", "Works orders"], ["buying", "Buying"], ["bom", "Bill of materials"]];
const STATUS: Record<Status, string> = { waiting: "Waiting", ready: "Ready", started: "Started", done: "Done" };

// ------------------------------------------------------------------ pieces

const badge = (s: Status) => html`<span class="badge ${s}">${STATUS[s]}</span>`;
const orderLink = (o: Order) => html`<button class="link" data-order="${o.key}"><span class="number">${orderNumber(o.number)}</span> ${o.name}</button>`;
const itemLink = (i: Item) => html`<button class="link" data-item="${i.key}">${i.name}</button>`;
const issueLink = (n: number | null) => n !== null && state.tracker && html`<button class="link away" data-url="${state.tracker}${n}">Issue #${n}</button>`;
const thumb = (i: Item | undefined) => html`<span class="thumb" ${i?.models.some((m) => m.path) && html`data-thumb="${i.key}"`}></span>`;
const card = (title: string, body: Value, more: Value = "") => html`<section class="card"><div class="head"><span>${title}</span>${more}</div>${body}</section>`;
const none = (text: string) => html`<p class="pad muted">${text}</p>`;
const and = (...of: Value[]) => of.filter(Boolean).flatMap((v, n) => (n ? [", ", v] : [v]));
/** Text with `code` in it. */
const prose = (text: string) => text.split("`").map((t, n) => (n % 2 ? html`<code>${t}</code>` : html`${t}`));
const makers = (key: string) => [...orders.values()].filter((o) => o.item === key);
const coming = (i: Item) => (i.made ? 0 : i.bought - i.arrived);

/** What isn't known yet about an amount of money. */
function unknowns({ unpriced = 0, undesigned = 0 }): string {
  return [unpriced && `${unpriced} without a price`, undesigned && `${undesigned} not designed`].filter(Boolean).join(", ");
}

function costText(i: Item, times = 1): Html {
  const { known, unpriced } = i.cost;
  const rest = unknowns(i.cost);
  if (!known && rest) return html`<span class="muted">${i.made ? (unpriced ? rest : "not designed yet") : "no price"}</span>`;
  return html`${money(known * times)}${rest && html` <span class="muted">+ ${rest}</span>`}`;
}

/** What an order still lacks: to be bought, on its way, or to be made. */
function lacks(o: Order) {
  const parts = o.waits.flatMap((w) => (w.kind === "part" ? [{ i: items.get(w.item)!, short: w.short, buy: w.short - w.coming }] : []));
  const buy = parts.filter((p) => !p.i.made && p.buy > 1e-6).map((p) => ({ ...p, packs: Math.ceil(p.buy / p.i.pack - 1e-6) }));
  const unpriced = buy.filter((p) => p.i.price === null).length;
  return {
    buy,
    now: buy.filter((p) => p.i.released),
    cost: buy.reduce((t, p) => t + (p.i.price ?? 0) * p.packs, 0),
    unpriced,
    coming: parts.filter((p) => !p.i.made && p.buy <= 1e-6),
    make: parts.filter((p) => p.i.made),
    orders: o.waits.flatMap((w) => (w.kind === "order" ? [orders.get(w.order)!] : [])),
    holds: o.waits.flatMap((w) => (w.kind === "hold" ? [w.text] : [])),
  };
}

const priced = (cost: number, unpriced: number) => [cost > 0 && money(cost), unpriced > 0 && unknowns({ unpriced })].filter(Boolean).join(" + ");

function waitsShort(o: Order): string {
  const { buy, coming, make, orders: after, holds } = lacks(o);
  const first = after.map((a) => orderNumber(a.number));
  return [holds.length && "a design", first.length > 3 ? plural(first.length, "order") : first.join(", "), make.length && `${make.length} to make`, buy.length && `${buy.length} to buy`, coming.length && `${coming.length} on the way`].filter(Boolean).join(", ");
}

// ------------------------------------------------------------------ pages

function next(): Html {
  const all = [...orders.values()].filter((o) => !o.dropped);
  const is = (s: Status) => all.filter((o) => o.status === s);
  // Orders that nothing but shopping holds up, with nothing on the list that has to wait.
  const wanted = is("waiting").flatMap((o) => {
    const l = lacks(o);
    return l.buy.length && l.now.length === l.buy.length && !l.make.length && !l.orders.length && !l.holds.length ? [{ o, l }] : [];
  });
  const holds = is("waiting").filter((o) => o.hold);
  const { spent, to_spend, unpriced, undesigned, paid_unknown } = state.money;
  const made = (o: Order) => (o.item ? items.get(o.item) : undefined);
  const row = (o: Order, more: Value) => html`<li>${thumb(made(o))}<span class="grow">${orderLink(o)}</span><span class="muted">${more}</span></li>`;
  const lost = !state.folder && state.items.some((i) => i.models.some((m) => m.id === null));
  return html`
    <header><h1>${state.name}</h1></header>
    ${lost && html`<p class="note tools"><span class="grow">Tell JobView where the project's files are to see its parts in 3D.</span><button data-folder>Choose the folder…</button></p>`}
    <dl class="totals">
      <div class="card"><dt>Works orders done</dt><dd>${is("done").length} of ${all.length}</dd></div>
      <div class="card"><dt>Spent</dt><dd>${money(spent)}</dd>${paid_unknown > 0 && html`<p class="muted">${plural(paid_unknown, "purchase")} without an amount</p>`}</div>
      <div class="card"><dt>Still to buy, at least</dt><dd>${money(to_spend)}</dd><p class="muted">${and(unpriced > 0 && html`<button class="link away" data-filter="unpriced">${plural(unpriced, "part")} without a price</button>`, undesigned > 0 && `${plural(undesigned, "order")} not designed`)}</p></div>
    </dl>
    ${card("Progress", html`<ul class="rows stages">${state.stages.map((s) => {
      const of = all.filter((o) => o.stage === s);
      const n = (x: Status) => of.filter((o) => o.status === x).length;
      const parts = (["done", "started", "ready"] as const).filter((x) => n(x));
      return html`<li><button class="link" data-stage="${s}">${s}</button><span class="bar">${parts.map((x) => html`<i class="${x}" style="flex:${n(x)}"></i>`)}<i style="flex:${n("waiting")}"></i></span><span class="muted">${[...parts, "waiting" as const].filter((x) => n(x)).map((x) => `${n(x)} ${x}`).join(", ")}</span></li>`;
    })}</ul>`)}
    ${is("started").length > 0 && card("In progress", html`<ul class="rows">${is("started").map((o) => row(o, `${o.ticked.filter(Boolean).length} of ${plural(o.steps.length, "step")}`))}</ul>`)}
    <div class="two">
      <div>
        ${card("Ready to start", is("ready").length ? html`<ul class="rows">${is("ready").map((o) => row(o, o.stage))}</ul>` : none("Nothing. Everything left waits for parts or other orders."))}
        ${holds.length > 0 && card("Not designed yet", html`<ul class="rows">${holds.map((o) => html`<li>${thumb(undefined)}<span class="grow">${orderLink(o)}<br /><span class="muted">${o.hold}</span></span></li>`)}</ul>`)}
      </div>
      <div>
        ${card("Buy next", wanted.length ? html`<ul class="rows">${wanted.map(({ o, l }) => row(o, html`${plural(l.buy.length, "part")}<br />${priced(l.cost, l.unpriced)}`))}</ul>` : none("Nothing right now."), html`<span class="plain">All that these orders lack</span>`)}
        ${state.purchases.some((p) => !p.arrived_on) && html`<section>${deliveries()}</section>`}
      </div>
    </div>
    <p class="muted foot">Quantities read from the project's repository at ${state.commit}.${state.folder && html` 3D models from <code>${state.folder}</code>. <button class="link away" data-folder>Change…</button>`}</p>`;
}

/** What is on its way, by shop and day. */
function deliveries(): Html[] {
  const by = Map.groupBy(state.purchases.filter((p) => !p.arrived_on), (p) => `${p.supplier}\n${p.ordered_on}`);
  return [...by.values()].map((of) => card(`${of[0]!.supplier || "Shop not noted"}, ${day(of[0]!.ordered_on)}`, html`<ul class="rows">${of.map((p) => {
    const i = items.get(p.item)!;
    return html`<li>${thumb(i)}<span class="grow">${itemLink(i)}</span><span class="muted">${amount(p.qty, i.unit)}</span><button class="small" data-arrive="${p.id}">Arrived</button></li>`;
  })}</ul>`, of.length > 1 && html`<button class="small" data-arrive="${of.map((p) => p.id).join(" ")}">All ${of.length} arrived</button>`));
}

const found = (...text: string[]) => text.join(" ").toLowerCase().includes(search.trim().toLowerCase());

function tools(choices: [string, string][], what: string, more: Value = ""): Html {
  return html`<div class="tools">
    <input type="search" id="search" placeholder="Search" aria-label="Search" value="${search}" />
    ${choices.length > 0 && html`<div class="group" role="group" aria-label="Show">${choices.map(([k, name]) => html`<button data-filter="${k}" aria-pressed="${String(filter[page] === k)}">${name}</button>`)}</div>`}
    ${more}<span class="spacer"></span><button data-export="${what}">Save as spreadsheet…</button>
  </div>`;
}

function ordersPage(): Html {
  const shown = [...orders.values()].filter((o) => (filter.orders === "all" || o.status === filter.orders) && found(orderNumber(o.number), o.name, o.stage));
  return html`<header><h1>Works orders</h1></header>
    ${tools([["all", "All"], ["ready", "Ready"], ["started", "Started"], ["waiting", "Waiting"], ["done", "Done"]], "orders")}
    ${!shown.length && none("None.")}
    ${state.stages.map((s) => {
      const of = shown.filter((o) => o.stage === s);
      const done = of.filter((o) => o.status === "done").length;
      return of.length > 0 && html`<div id="stage-${state.stages.indexOf(s)}">${card(s, html`<table class="pick"><thead><tr><th class="wo">Number</th><th>Works order</th><th class="st">Status</th><th class="wait">Waits for</th></tr></thead><tbody>
        ${of.map((o) => html`<tr data-order="${o.key}"><td class="number">${orderNumber(o.number)}</td><td><div class="named">${thumb(o.item ? items.get(o.item) : undefined)}<span><button class="link">${o.name}</button>${o.dropped && html` <span class="muted">no longer in the plan</span>`}</span></div></td><td>${badge(o.status)}</td><td class="muted">${waitsShort(o)}</td></tr>`)}
      </tbody></table>`, html`<span class="plain">${done} of ${of.length} done</span>`)}</div>`;
    })}`;
}

function buyingPage(): Html {
  const view = filter.buying!;
  const pick: Record<string, (i: Item) => boolean> = {
    buy: (i) => i.packs_to_buy > 0,
    ticked: (i) => basket.has(i.key),
    way: (i) => coming(i) > 0,
    here: (i) => i.arrived > 0,
    unpriced: (i) => i.packs_to_buy > 0 && i.price === null,
    all: () => true,
  };
  const shown = state.items.filter((i) => !i.made && pick[view]!(i) && found(i.name, i.mpn, i.supplier, i.category));
  const total = (of: Item[]) => priced(of.reduce((t, i) => t + (i.price ?? 0) * i.packs_to_buy, 0), of.filter((i) => i.packs_to_buy > 0 && i.price === null).length) || money(0);
  const heading = (i: Item) => (byShop ? i.supplier || "Shop not chosen" : i.category);
  const choices: [string, string][] = [["buy", "To buy"], ["way", "On its way"], ["here", "Here"], ["unpriced", "No price"], ["all", "All"]];
  if (basket.size) choices.splice(1, 0, ["ticked", `Ticked (${basket.size})`]);
  const row = (i: Item) => html`<tr data-item="${i.key}" class="${selected === i.key && "on"}">
    <td class="tick"><input type="checkbox" data-tick="${i.key}" aria-label="Tick ${i.name}" ${basket.has(i.key) && html`checked`} /></td>
    <td><div class="named">${thumb(i)}<span><button class="link">${i.name}</button>${!i.released && i.packs_to_buy > 0 && html`<br /><span class="muted">Wait for ${orderNumber(orders.get(i.gate!)!.number)}</span>`}${i.dropped && html`<br /><span class="muted">no longer in the plan</span>`}</span></div></td>
    <td class="n">${amount(i.needed, i.unit)}</td><td class="n">${i.arrived ? amount(i.arrived, i.unit) : html`<span class="muted">–</span>`}</td>
    <td class="n">${i.packs_to_buy ? packs(i, i.packs_to_buy) : html`<span class="muted">–</span>`}</td>
    <td class="n">${view === "unpriced" ? html`<input data-price="${i.key}" inputmode="decimal" placeholder="${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`}" aria-label="Price of ${i.name}, £" />` : i.price === null ? html`<span class="muted">none</span>` : money(i.price)}</td>
    <td class="n">${i.price !== null && i.packs_to_buy > 0 && money(i.price * i.packs_to_buy)}</td></tr>`;
  return html`<header><h1>Buying</h1></header>
    ${tools(choices, "buying", html`<div class="group" role="group" aria-label="Sort by"><button data-by="kind" aria-pressed="${String(!byShop)}">By kind</button><button data-by="shop" aria-pressed="${String(byShop)}">By shop</button></div>`)}
    ${shown.length ? html`<p class="tools muted">${plural(shown.length, "part")}.${shown.some((i) => i.packs_to_buy > 0) && ` Still to buy: ${total(shown)}.`}${view === "unpriced" && " Write a price and press Tab for the next one."}</p>` : none("None.")}
    ${view === "way" ? deliveries() : [...Map.groupBy(shown, heading)].map(([name, of]) => card(name, html`<table class="pick"><thead><tr><th class="tick"><input type="checkbox" data-tick-all="${of.map((i) => i.key).join("\n")}" aria-label="Tick all of ${name}" ${of.every((i) => basket.has(i.key)) && html`checked`} /></th><th>Part</th><th class="n q">Needed</th><th class="n q">Here</th><th class="n q">To buy</th><th class="n p">Price, £</th><th class="n p">Cost</th></tr></thead><tbody>${of.map(row)}</tbody></table>`, html`<span class="plain">${total(of)}</span>`))}`;
}

const packs = (i: Item, n: number) => (i.pack === 1 ? amount(n, i.unit) : `${amount(n)} × ${amount(i.pack, i.unit)}`);

function bomPage(): Html {
  const children = Map.groupBy(state.lines, (l) => l.parent);
  // A search opens the way to what it finds.
  const hits = new Map<string, boolean>();
  const hit = (key: string): boolean => {
    if (!hits.has(key)) hits.set(key, found(items.get(key)!.name, items.get(key)!.mpn) || (children.get(key) ?? []).some((l) => hit(l.child)));
    return hits.get(key)!;
  };
  const rows = (key: string, qty: number, all: number, level: number, path: string): Html[] => {
    if (search && !hit(key)) return [];
    const i = items.get(key)!;
    const inside = children.get(key) ?? [];
    const here = `${path}/${key}`;
    const wide = search ? !shut.has(here) : open.has(here);
    return [
      html`<tr data-item="${key}" class="${selected === key && "on"}"><td style="padding-left:${level * 20 + 8}px"><div class="named">${inside.length ? html`<button class="twist" data-open="${here}" aria-expanded="${String(wide)}" aria-label="Parts of ${i.name}"></button>` : html`<span class="twist"></span>`}${thumb(i)}<button class="link">${i.name}</button></div></td><td class="n">${amount(qty, i.unit)}</td><td class="n">${amount(all, i.unit)}</td><td class="n cost">${costText(i, all)}</td></tr>`,
      ...(wide ? inside.flatMap((l) => rows(l.child, l.qty, all * l.qty, level + 1, here)) : []),
    ];
  };
  const table = (of: string[]) => {
    const body = of.flatMap((k) => rows(k, 1, 1, 0, ""));
    return body.length ? html`<table class="pick bom"><thead><tr><th>Part</th><th class="n q">Quantity</th><th class="n q">In all</th><th class="n c">Cost</th></tr></thead><tbody>${body}</tbody></table>` : none("None.");
  };
  return html`<header><h1>Bill of materials</h1></header>
    ${tools([], "bom")}
    <p class="tools muted">Costs here are for what is used, so part of a reel counts as part of its price. Buying shows whole packs.</p>
    ${card("The station", table([state.root]))}
    ${card("Trial pieces", table(state.items.filter((i) => i.trial).map((i) => i.key)))}`;
}

// ------------------------------------------------------------------ details

/** The 3D view of a part, and the files it can show. */
function modelCard(i: Item): Html {
  const n = Math.min(chosen.get(i.key) ?? Math.max(i.models.findIndex((m) => m.path), 0), i.models.length - 1);
  const m = i.models[n];
  const add = html`<button class="small" data-add-model="${i.key}">Add a file…</button>`;
  if (!m) return html`<div class="card"><div class="model-bar">${add}<span class="muted">STEP, STL, OBJ or 3MF. Or drop it here.</span></div></div>`;
  const base = (name: string) => name.split("/").pop()!;
  const label = (x: typeof m) => (x.parts.length ? `In ${base(x.name)}` : base(x.name));
  return html`<div class="card">
    <div class="view" ${m.path && html`data-view="${i.key}" data-n="${n}"`}>${!m.path && html`<p>${m.id === null && !state.folder ? html`<button data-folder>Choose the project's folder…</button>` : `${m.name} isn't there.`}</p>`}</div>
    <div class="model-bar">
      ${i.models.length > 1 && html`<div class="group" role="group" aria-label="Model file">${i.models.map((x, at) => html`<button class="small" data-model="${i.key}" data-n="${at}" aria-pressed="${String(at === n)}" title="${x.name}">${label(x)}</button>`)}</div>`}
      ${m.path && html`<button class="small" data-stepview="${i.key}" data-n="${n}" title="${m.name}">Open in StepView</button><button class="small" data-fit>Fit</button>`}
      ${add}${m.id !== null && html`<button class="small" data-remove-model="${m.id}">${removing === m.id ? "Really remove this copy?" : "Remove"}</button>`}
    </div></div>`;
}

function missing(o: Order): Value {
  if (!o.waits.length) return "";
  const l = lacks(o);
  const line = (what: Value, more: Value) => html`<p><span>${what}</span><span class="muted">${more}</span></p>`;
  const list = (of: { i: Item; short: number }[]) => html`<ul class="rows">${of.map(({ i, short }) => html`<li>${thumb(i)}<span class="grow">${itemLink(i)}</span><span class="muted">${amount(short, i.unit)} short</span></li>`)}</ul>`;
  const parts = [...l.make, ...l.buy, ...l.coming];
  return card("Waits for", html`<div class="pad missing">
      ${l.holds.map((h) => html`<p>${h}</p>`)}
      ${l.orders.map((a) => html`<p>${orderLink(a)}${badge(a.status)}</p>`)}
      ${l.make.length > 0 && line(`${plural(l.make.length, "part")} to make`, `${l.make.filter(({ i }) => makers(i.key).some((m) => m.status === "ready")).length} ready to start`)}
      ${l.coming.length > 0 && line(`${plural(l.coming.length, "part")} on the way`, "")}
      ${l.buy.length > 0 && line(`${plural(l.buy.length, "part")} to buy`, priced(l.cost, l.unpriced))}
      ${l.now.length > 0 && html`<div class="actions"><button data-tick-order="${o.key}">Tick ${l.now.length === 1 ? "it" : `these ${l.now.length}`} in Buying</button>${l.now.length < l.buy.length && html`<span class="muted">${l.buy.length - l.now.length} can't be ordered yet</span>`}</div>`}
    </div>${parts.length > 0 && html`<details ${opened.has(o.key) && html`open`} data-details="${o.key}"><summary>Show ${plural(parts.length, "part")}</summary>${list(parts)}</details>`}`);
}
const opened = new Set<string>();

function orderPage(o: Order): Html {
  const parts = [...Object.entries(o.parts).map(([k, q]) => [k, q, true] as const), ...Object.entries(o.needs).map(([k, q]) => [k, q, false] as const)];
  const later = [...orders.values()].filter((l) => l.after.includes(o.key) || (o.item && l.parts[o.item]));
  const gates = state.items.filter((i) => i.gate === o.key);
  const taken = o.status === "started" || o.status === "done";
  const left = o.ticked.filter((t) => !t).length;
  const item = o.item && items.get(o.item);
  return html`
    <header><button data-back>‹ ${PAGES.find(([k]) => k === page)![1]}</button><span class="number">${orderNumber(o.number)}</span><h1>${o.name}</h1>${badge(o.status)}
      <span class="muted">${o.stage}${o.started_on && ` · started ${day(o.started_on)}`}${o.done_on && ` · done ${day(o.done_on)}`}</span><span class="spacer"></span>
      <span class="actions">
        ${o.status === "started" && left > 0 && html`<span class="muted">${plural(left, "step")} to go</span>`}
        ${taken && html`<button data-do="reopen">Back to not started</button>`}
        ${o.status === "ready" && html`<button class="primary" data-do="start">Start</button>`}
        ${o.status === "started" && html`<button class="primary" data-do="finish" ${left > 0 && html`disabled`}>Finish</button>`}
      </span></header>
    ${o.note && html`<p class="note tools">${o.note}</p>`}
    <div class="order">
      <div>
        ${card("Steps", html`<ol class="steps">${o.steps.map((s, n) => html`<li><label><input type="checkbox" data-step="${n}" ${o.ticked[n] && html`checked`} ${o.status !== "started" && html`disabled`} /><span>${prose(s)}</span></label></li>`)}</ol>`, html`<span class="plain">${taken ? `${o.steps.length - left} of ${o.steps.length}` : "Start the order to tick them"}</span>`)}
        ${card("Notes", html`<div class="pad"><textarea id="note" rows="3" aria-label="Notes" placeholder="Measurements, problems, changes">${o.my_note}</textarea></div>`)}
        ${(later.length > 0 || gates.length > 0) && card("Opens the way to", html`<ul class="rows">${later.map((l) => html`<li><span class="grow">${orderLink(l)}</span>${badge(l.status)}</li>`)}${gates.length > 6 ? html`<li>Buying ${plural(gates.length, "part")}</li>` : gates.map((i) => html`<li><span>Buying: ${itemLink(i)}</span></li>`)}</ul>`)}
        <p class="muted foot">${o.source && html`File: <code>${o.source}</code><br />`}${issueLink(o.issue)}</p>
      </div>
      <div>
        ${item && html`<section>${modelCard(item)}</section>`}
        ${missing(o)}
        ${parts.length > 0 && card("Parts", html`<table><thead><tr><th>Part</th><th class="n">Needs</th><th class="n">${taken ? "" : "Here"}</th></tr></thead><tbody>${parts.map(([k, q, used]) => {
          const i = items.get(k);
          if (!i) return html`<tr><td>${k}</td><td class="n">${amount(q)}</td><td></td></tr>`;
          const here = used ? i.free : i.arrived;
          return html`<tr><td><div class="named">${thumb(i)}<span>${itemLink(i)}${!used && html` <span class="muted">not used up</span>`}</span></div></td><td class="n">${amount(q, i.unit)}</td><td class="n ${!taken && here < q - 1e-6 && "bad"}">${!taken && amount(here, i.unit)}</td></tr>`;
        })}</tbody></table>`)}
      </div>
    </div>`;
}

function itemDetail(i: Item): Html {
  const uses = [...orders.values()].filter((o) => o.parts[i.key] || o.needs[i.key]);
  const bought = state.purchases.filter((p) => p.item === i.key);
  return html`
    <header><div><p class="muted">${i.category}</p><h2>${i.name}</h2></div><button class="icon" data-close aria-label="Close">✕</button></header>
    ${modelCard(i)}
    <dl class="facts">
      ${i.mpn && html`<div><dt>Part number</dt><dd>${i.mpn}</dd></div>`}
      ${!i.dropped && html`<div><dt>Needed</dt><dd>${amount(i.needed || 1, i.unit)}</dd></div>`}
      <div><dt>${i.made ? "Made and free" : "Here and free"}</dt><dd>${amount(i.free, i.unit)}</dd></div>
      ${coming(i) > 0 && html`<div><dt>On its way</dt><dd>${amount(coming(i), i.unit)}</dd></div>`}
      ${i.made && html`<div><dt>Cost of one</dt><dd>${costText(i)}</dd></div>`}
    </dl>
    ${i.note && html`<p class="note">${i.note}</p>`}
    ${i.made && html`<section><div class="head"><span>Made by</span></div><ul class="rows">${makers(i.key).map((o) => html`<li><span class="grow">${orderLink(o)}</span>${badge(o.status)}</li>`)}</ul></section>`}
    ${!i.made && !i.released && i.packs_to_buy > 0 && html`<p class="note warn">Don't order yet. First finish ${orderLink(orders.get(i.gate!)!)}.</p>`}
    ${!i.made && html`
      <section><div class="head"><span>Price</span></div><form id="price">
        <label>Price ${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`}, £ <input name="price" inputmode="decimal" value="${i.price ?? ""}" placeholder="unknown" /></label>
        <label>Shop <input name="supplier" value="${i.supplier}" /></label>
        <label class="wide">Link <input name="url" type="url" value="${i.url}" placeholder="https://" /></label>
        <p class="actions"><button>Save price</button>${i.url && html`<button type="button" class="link away" data-url="${i.url}">Open the shop's page</button>`}${i.price_date && html`<span class="muted">Checked ${day(i.price_date)}</span>`}</p>
      </form></section>
      <section><div class="head"><span>Record a purchase</span></div><form id="buy">
        <label>${i.pack === 1 ? "How many" : `Packs of ${amount(i.pack, i.unit)}`} <input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" /></label>
        <label>Paid in all, £ <input name="paid" inputmode="decimal" placeholder="unknown" /></label>
        <label>Date <input name="date" type="date" required value="${today()}" /></label>
        <label class="check"><input name="arrived" type="checkbox" /> It's already here</label>
        <p class="actions"><button class="primary">Record it</button><span class="muted">This only notes it. It orders nothing.</span></p>
      </form></section>`}
    ${bought.length > 0 && html`<section><div class="head"><span>Bought</span></div><ul class="rows">${bought.map((p) => html`<li><span class="grow">${amount(p.qty, i.unit)}, ${p.paid === null ? "amount unknown" : money(p.paid)}<br /><span class="muted">${day(p.ordered_on)}${p.arrived_on ? ` · arrived ${day(p.arrived_on)}` : ""}</span></span>
      <span>${!p.arrived_on && html`<button class="small" data-arrive="${p.id}">It arrived</button> `}<button class="small" data-unbuy="${p.id}">Remove</button></span></li>`)}</ul></section>`}
    ${uses.length > 0 && html`<section><div class="head"><span>Used in</span></div><ul class="rows">${uses.map((o) => html`<li><span class="grow">${orderLink(o)}</span><span class="muted">${amount(o.parts[i.key] ?? o.needs[i.key]!, i.unit)}</span></li>`)}</ul></section>`}
    <p class="muted foot">${issueLink(i.issue)}</p>`;
}

// ------------------------------------------------------------------ recording purchases

function drawBasket(): void {
  for (const k of basket) if (!items.has(k)) basket.delete(k);
  const of = [...basket].map((k) => items.get(k)!);
  basketBar.hidden = !of.length;
  basketBar.innerHTML = html`<span>${plural(of.length, "part")} ticked</span><button data-untick>Clear</button><button class="primary" data-record>Record as bought…</button>`.text;
}

function openRecord(): void {
  const shops = Map.groupBy([...basket].map((k) => items.get(k)!), (i) => i.supplier);
  const early = [...basket].filter((k) => !items.get(k)!.released).length;
  record.innerHTML = html`<form id="record-form"><h2 id="record-title">Record purchases</h2><p class="muted">This only notes what you bought. It orders nothing.</p>
    ${early > 0 && html`<p class="note warn">${plural(early, "part")} should wait for another works order.</p>`}
    ${[...shops].map(([shop, of], n) => html`<h3>${shop || "Shop not chosen"}</h3>${!shop && html`<label>Shop <input name="shop-${n}" /></label>`}
      <table><thead><tr><th>Part</th><th class="q">How many</th><th class="p">Paid in all, £</th></tr></thead><tbody>${of.map((i) => html`<tr data-line="${i.key}" data-shop="${shop ? "" : `shop-${n}`}"><td>${i.name}</td>
        <td><label class="named"><input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" aria-label="How many ${i.name}" />${i.pack !== 1 && html`<span class="muted">× ${amount(i.pack, i.unit)}</span>`}</label></td>
        <td><input name="paid" inputmode="decimal" placeholder="unknown" aria-label="Paid for ${i.name}, £" /></td></tr>`)}</tbody></table>`)}
    <div class="fields"><label>Date <input name="date" type="date" required value="${today()}" /></label><label class="check"><input name="arrived" type="checkbox" /> It's all here already</label><button type="button" data-fill>Fill in the listed prices</button></div>
    <p class="muted" id="record-sum"></p>
    <div class="actions"><button type="button" data-cancel>Cancel</button><button class="primary">Record ${plural(basket.size, "purchase")}</button></div></form>`.text;
  record.showModal();
  sumRecord();
}

const lines = () => [...record.querySelectorAll<HTMLElement>("[data-line]")].map((row) => {
  const field = (name: string) => row.querySelector<HTMLInputElement>(`[name="${name}"]`)!;
  return { row, item: row.dataset.line!, packs: field("packs"), paid: field("paid") };
});

function sumRecord(): void {
  const paid = lines().map((l) => readMoney(l.paid.value));
  const blank = paid.filter((p) => p === null).length;
  $("record-sum").textContent = `In all: ${money(paid.reduce<number>((t, p) => t + (p || 0), 0))}${blank ? `, and ${blank} without an amount` : ""}.`;
}

async function saveRecord(form: HTMLFormElement): Promise<void> {
  const data = new FormData(form);
  const bought = lines().map((l) => ({
    item: l.item,
    packs: Number(l.packs.value),
    paid: readMoney(l.paid.value),
    supplier: l.row.dataset.shop ? String(data.get(l.row.dataset.shop) ?? "").trim() : items.get(l.item)!.supplier,
  }));
  const wrong = lines().find((l) => Number.isNaN(readMoney(l.paid.value)));
  if (wrong) {
    wrong.paid.focus();
    $("record-sum").textContent = "Write the amount like 12.50.";
    return;
  }
  const was = [...basket];
  basket.clear();
  if (filter.buying === "ticked") filter.buying = "buy";
  if (await apply({ do: "buy", lines: bought, date: String(data.get("date")), arrived: data.get("arrived") === "on" })) {
    record.close();
    say(`${plural(bought.length, "purchase")} recorded.`);
  } else {
    was.forEach((k) => basket.add(k));
    $("record-sum").textContent = message.textContent;
    draw();
  }
}

// ------------------------------------------------------------------ drawing

function draw(): void {
  nav.innerHTML = html`${PAGES.map(([k, name]) => html`<button data-page="${k}" ${page === k && html`aria-current="page"`}>${name}</button>`)}`.text;
  drawMain();
  drawDetail();
  drawBasket();
}

function drawMain(): void {
  const top = main.scrollTop;
  const order = openOrder && orders.get(openOrder);
  if (!order) openOrder = null;
  main.innerHTML = (order ? orderPage(order) : { next, orders: ordersPage, buying: buyingPage, bom: bomPage }[page]!()).text;
  main.scrollTop = top;
  place(main);
  fillThumbs(items);
}

function drawDetail(): void {
  const top = detail.scrollTop;
  const it = selected ? items.get(selected) : undefined;
  if (!it) selected = null;
  detail.hidden = !it;
  detail.innerHTML = it ? itemDetail(it).text : "";
  detail.scrollTop = top;
  place(detail);
}

/** The 3D view of the page and that of the side panel. Drawing the page again keeps them, turned as they were. */
const views = new Map<HTMLElement, { viewer: Viewer; shows: string }>();

function place(where: HTMLElement): void {
  const slot = where.querySelector<HTMLElement>("[data-view]");
  if (!slot) return;
  const [item, n] = [slot.dataset.view!, Number(slot.dataset.n)];
  const m = items.get(item)!.models[n]!;
  let view = views.get(where);
  if (!view) views.set(where, (view = { viewer: new Viewer(), shows: "" }));
  const { viewer } = view;
  slot.prepend(viewer.el);
  const shows = [m.path, m.version, ...m.parts].join("\n");
  if (view.shows === shows) return;
  view.shows = shows;
  viewer.clear();
  const tell = (text: string) => {
    const at = where.querySelector("[data-view]");
    if (view.shows !== shows || !at) return;
    at.querySelector("p")?.remove();
    if (text) at.append(Object.assign(document.createElement("p"), { textContent: text }));
  };
  tell("Loading…");
  const loading = api.model(item, n, m);
  after(loading);
  loading.then(
    (model) => {
      if (view.shows !== shows) return; // another one was chosen meanwhile
      viewer.show(model, m.parts, "ghost");
      tell("");
    },
    (e) => {
      tell(String(e));
      view.shows = "";
    },
  );
}

function take(s: State): void {
  state = s;
  items = new Map(s.items.map((i) => [i.key, i]));
  orders = new Map(s.orders.map((o) => [o.key, o]));
}

function say(text: string, bad = false): void {
  message.textContent = text;
  message.classList.toggle("bad", bad);
  message.hidden = !text;
}

/** False if it was refused. */
async function apply(change: Change, redraw = true): Promise<boolean> {
  say("");
  try {
    take(await api.change(change));
  } catch (e) {
    say(String(e), true);
    if (redraw) draw();
    return false;
  }
  if (redraw) {
    // Drawing again would lose the place of someone using the keyboard.
    const at = document.activeElement as HTMLElement | null;
    const step = at?.dataset.step;
    draw();
    if (step) main.querySelector<HTMLElement>(`[data-step="${step}"]`)?.focus();
  }
  return true;
}

function select(key: string): void {
  selected = key;
  removing = null;
  drawMain();
  drawDetail();
  detail.scrollTop = 0;
}

function goTo(key: string): void {
  if (!openOrder) listTop = main.scrollTop;
  [openOrder, selected, removing] = [key, null, null];
  draw();
  main.scrollTop = 0;
}

function back(): void {
  openOrder = null;
  draw();
  main.scrollTop = listTop;
}

async function chooseFolder(): Promise<void> {
  const path = await api.pickFolder(`Where are the files of ${state.name}?`);
  if (path) await apply({ do: "folder", path });
}

async function addModel(item: string, path: string | null): Promise<void> {
  if (!path) return;
  chosen.set(item, 0); // the user's own come first, the newest before the others
  if (await apply({ do: "add_model", item, path })) say("Added. JobView keeps its own copy.");
}

// ------------------------------------------------------------------ what the user does

document.addEventListener("click", async (event) => {
  const target = event.target as Element;
  if (target === message) return say("");
  if (target.closest("input, .tick")) return;
  const at = target.closest<HTMLElement>("button, tr[data-order], tr[data-item]");
  if (!at) return;
  const d = at.dataset;
  if (d.page) {
    [page, search, openOrder] = [d.page, "", null];
    draw();
    main.scrollTop = 0;
  } else if (d.stage) {
    [page, search, filter.orders] = ["orders", "", "all"];
    draw();
    $(`stage-${state.stages.indexOf(d.stage)}`).scrollIntoView();
  } else if (d.filter) {
    if (d.filter === "unpriced") page = "buying";
    filter[page] = d.filter;
    draw();
    main.scrollTop = 0;
    main.querySelector<HTMLElement>(`[data-filter="${d.filter}"]`)?.focus();
  } else if (d.by) {
    byShop = d.by === "shop";
    drawMain();
    main.querySelector<HTMLElement>(`[data-by="${d.by}"]`)?.focus();
  } else if (d.open) {
    const set = search ? shut : open;
    if (!set.delete(d.open)) set.add(d.open);
    drawMain();
    main.querySelector<HTMLElement>(`[data-open="${CSS.escape(d.open)}"]`)?.focus();
  } else if (d.url) {
    api.openLink(d.url);
  } else if (d.export) {
    try {
      if (await api.exportList(d.export, `cj4-${d.export}-${today()}.csv`)) say("Saved.");
    } catch (e) {
      say(String(e), true);
    }
  } else if ("back" in d) {
    back();
  } else if ("close" in d) {
    selected = null;
    drawMain();
    drawDetail();
  } else if (d.do) {
    await apply({ do: d.do as "start" | "finish" | "reopen", order: openOrder! });
  } else if (d.arrive) {
    await apply({ do: "arrive", ids: d.arrive.split(" ").map(Number), date: today() });
  } else if (d.unbuy) {
    await apply({ do: "unbuy", id: Number(d.unbuy) });
  } else if (d.tickOrder) {
    basket.clear();
    for (const { i } of lacks(orders.get(d.tickOrder)!).now) basket.add(i.key);
    [page, search, openOrder, filter.buying] = ["buying", "", null, "ticked"];
    draw();
    main.scrollTop = 0;
  } else if ("untick" in d) {
    basket.clear();
    if (filter.buying === "ticked") filter.buying = "buy";
    draw();
  } else if ("record" in d) {
    openRecord();
  } else if ("cancel" in d) {
    record.close();
  } else if ("fill" in d) {
    for (const l of lines()) {
      const { price } = items.get(l.item)!;
      if (price !== null && !l.paid.value) l.paid.value = (price * Number(l.packs.value)).toFixed(2);
    }
    sumRecord();
  } else if ("folder" in d) {
    await chooseFolder();
  } else if (d.model) {
    [removing] = [null, chosen.set(d.model, Number(d.n))];
    drawMain();
    drawDetail();
  } else if (d.stepview) {
    say("");
    await api.showInStepView(d.stepview, Number(d.n)).catch((e) => say(String(e), true));
  } else if ("fit" in d) {
    views.get(at.closest<HTMLElement>("#main, #detail")!)?.viewer.fit();
  } else if (d.addModel) {
    await addModel(d.addModel, await api.pickModel(`A model of ${items.get(d.addModel)!.name}`));
  } else if (d.removeModel) {
    const id = Number(d.removeModel);
    if (removing === id) {
      [...chosen.keys()].filter((k) => items.get(k)?.models.some((m) => m.id === id)).forEach((k) => chosen.delete(k));
      await apply({ do: "remove_model", id });
    } else {
      removing = id;
      drawMain();
      drawDetail();
    }
  } else {
    const row = at.closest<HTMLElement>("[data-order], [data-item]");
    if (row?.dataset.order) goTo(row.dataset.order);
    else if (row?.dataset.item) select(row.dataset.item);
  }
});

document.addEventListener("toggle", (event) => {
  const at = event.target as HTMLDetailsElement;
  const key = at.dataset?.details;
  if (key) opened[at.open ? "add" : "delete"](key);
}, true);

// A model file dropped on the window goes to the part that is showing.
api.onDrop(async (paths) => {
  const item = selected ?? (openOrder && orders.get(openOrder)?.item);
  if (!item) return say("Open a part first, then drop its model file.", true);
  for (const path of paths) await addModel(item, path);
});

document.addEventListener("input", (event) => {
  const at = event.target as HTMLInputElement;
  if (record.contains(at)) return sumRecord();
  if (at.id !== "search") return;
  search = at.value;
  shut.clear();
  const place = at.selectionStart ?? search.length;
  drawMain();
  const again = $<HTMLInputElement>("search");
  again.focus();
  again.setSelectionRange(place, place);
});

document.addEventListener("change", async (event) => {
  const at = event.target as HTMLInputElement;
  if (at.id === "note") {
    // Not drawn again: that could swallow the click that took the user out of the box.
    await apply({ do: "note", order: openOrder!, text: at.value }, false);
  } else if (at.dataset.price) {
    const price = readMoney(at.value);
    const i = items.get(at.dataset.price)!;
    if (Number.isNaN(price)) return say("Write the amount like 12.50.", true);
    // Not drawn again: the row would go, and with it the place of someone filling in several.
    if (await apply({ do: "price", item: i.key, price, supplier: i.supplier, url: i.url }, false)) say(price === null ? "Price removed." : `${i.name}: ${money(price)}.`);
  } else if (at.dataset.tick || at.dataset.tickAll) {
    for (const k of (at.dataset.tick ?? at.dataset.tickAll!).split("\n")) basket[at.checked ? "add" : "delete"](k);
    if (!basket.size && filter.buying === "ticked") filter.buying = "buy";
    drawMain();
    drawBasket();
    main.querySelector<HTMLElement>(at.dataset.tick ? `[data-tick="${CSS.escape(at.dataset.tick)}"]` : `[data-tick-all="${CSS.escape(at.dataset.tickAll!)}"]`)?.focus();
  } else if (at.dataset.step) {
    const o = orders.get(openOrder!)!;
    await apply({ do: "step", order: o.key, step: o.steps[Number(at.dataset.step)]!, done: at.checked });
  }
});

document.addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target as HTMLFormElement;
  if (form.id === "record-form") return saveRecord(form);
  const text = (name: string) => String(new FormData(form).get(name) ?? "").trim();
  const item = selected!;
  const pounds = readMoney(text(form.id === "price" ? "price" : "paid"));
  if (Number.isNaN(pounds)) return say("Write the amount like 12.50.", true);
  if (form.id === "price") {
    if (await apply({ do: "price", item, price: pounds, supplier: text("supplier"), url: text("url") })) say("Price saved.");
  } else {
    const arrived = text("arrived") === "on";
    if (await apply({ do: "buy", lines: [{ item, packs: Number(text("packs")), paid: pounds, supplier: items.get(item)!.supplier }], date: text("date"), arrived })) say("Purchase recorded.");
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || record.open || (event.target as Element).matches("input, textarea")) return;
  if (selected) {
    selected = null;
    drawMain();
    drawDetail();
  } else if (openOrder) back();
});

try {
  take(await api.load());
  open.add(`/${state.root}`);
  draw();
  // The edges and the parts without a colour of their own go by the theme.
  themeButton($<HTMLButtonElement>("theme"), () => {
    views.forEach((v) => (v.shows = ""));
    [main, detail].forEach(place);
  });
} catch (e) {
  say(String(e), true);
}

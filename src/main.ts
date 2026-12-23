import * as api from "./api.ts";
import { Html, type Value, amount, day, html, money, orderNumber, plural, readMoney, sum, today } from "./format.ts";
import * as edit from "./edit.ts";
import { about, lookUp, screen } from "./screen.ts";
import { themeButton } from "./theme.ts";
import { after, fillThumbs } from "./thumbs.ts";
import type { Backup, BackupAction, Change, Claude, Differs, Entry, Item, Order, Repo, Source, State, Status } from "./types.ts";
import { offerUpdates } from "./updates.ts";
import { Viewer } from "./viewer.ts";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const [nav, tools, list, main, detail, status, message] = [$("nav"), $("tools"), $("list"), $("main"), $("detail"), $("status"), $("message")];
const searchBox = $<HTMLInputElement>("search");
const record = $<HTMLDialogElement>("record");
const backupBox = $<HTMLDialogElement>("backup");
const projectBox = $<HTMLDialogElement>("project");
const claudeBox = $<HTMLDialogElement>("claude");
const historyBox = $<HTMLDialogElement>("history");
const problemsBox = $<HTMLDialogElement>("problems");
const planBox = $<HTMLDialogElement>("plan");

let state!: State;
let items = new Map<string, Item>();
let orders = new Map<string, Order>();
const itemOf = (key: string) => lookUp(items, "part", key);
const orderOf = (key: string) => lookUp(orders, "works order", key);
let page = "next";
/** The works order that is showing. */
let openOrder: string | null = null;
/** Where the user came from. */
const past: { page: string; openOrder: string | null; selected: string | null }[] = [];
/** The part in the panel at the side. */
let selected: string | null = null;
/** Which of its rows is meant, if the part is in several places. */
let spot: string | null = null;
let search = "";
/** How the backup stands, once known. */
let saved: Backup | undefined;
/** The project's repository, once known. */
let repo: Repo | undefined;
/** When its server was last asked, and what came of it. */
let looked: { at: number; error: string | null } | undefined;
let looking = false;
/** While the backup carries out what was chosen. */
let saving = false;
const filter: Record<string, string> = { orders: "all", buying: "buy" };
const open = new Set<string>();
/** Closed by hand during a search, which opens everything it finds. */
const shut = new Set<string>();
let byShop = false;
/** Ticked to be recorded as bought together. */
const basket = new Set<string>();
/** Which of its model files each part shows. */
const chosen = new Map<string, number>();
/** Which of a part's sources is in the form, or a new one. The first if none was chosen. */
let editing: { item: string; source: number | "new" } | null = null;
/** The part that gets a note on what was searched. */
let searching: string | null = null;
/** Asked once whether to remove this model file. */
let removing: string | null = null;

const PAGES: [string, string][] = [["next", "What's next"], ["orders", "Works orders"], ["buying", "Buying"], ["bom", "Bill of materials"]];
const ICONS: Record<string, string> = {
  next: "M5 4.5v15M5 5h13l-2.5 4 2.5 4H5",
  orders: "M7 4.5h10a1.5 1.5 0 0 1 1.5 1.5v14h-13V6A1.5 1.5 0 0 1 7 4.5zM9 9.5h6M9 13h6M9 16.5h3.5",
  buying: "M3.5 5h2.5l2 10.5h9.5l2-7.5H6.800M9.5 19.5h.01M16.5 19.5h.01",
  bom: "M5 5h5v4H5zM14 10h5v4h-5zM14 16.5h5v4h-5zM7.5 9v9.5H14M7.5 12H14",
};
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
function unknowns({ unpriced = 0, foreign = 0, undesigned = 0 }): string {
  return [unpriced && `${unpriced} without a price`, foreign && `${foreign} not priced in pounds`, undesigned && `${undesigned} not designed`].filter(Boolean).join(", ");
}

function costText(i: Item, times = 1): Html {
  const { known, unpriced, foreign } = i.cost;
  const rest = unknowns(i.cost);
  if (!known && rest) return html`<span class="muted">${i.made ? (unpriced || foreign ? rest : "not designed yet") : isForeign(i) ? quote(i.sources[0]!) + (i.pack === 1 ? "" : ` for ${amount(i.pack, i.unit)}`) : "no price"}</span>`;
  return html`${rest && html`<span class="muted">at least </span>`}${money(known * times)}${rest && html` <span class="muted">+ ${rest}</span>`}`;
}

/** Its price is known, but not in pounds. It is shown as quoted and is in no total. */
const isForeign = (i: Item) => i.price === null && i.sources[0]?.price != null;
const unpricedOf = (of: Item[]) => ({ unpriced: of.filter((i) => i.price === null && !isForeign(i)).length, foreign: of.filter(isForeign).length });
const quote = ({ price, currency }: Source) => (price === null ? "price unknown" : money(price, currency));
/** Marks a part that nobody knows where to buy. */
const sourceBadge = (i: Item) => i.no_source && html`<span class="badge started" title="${i.searched ? `Searched on ${day(i.searched.on)}. ${i.searched.note}` : "There is no shop and no link for it yet"}">${i.searched ? "nothing found" : "no source"}</span>`;

/** What an order still lacks: to be bought, on its way, or to be made. */
function lacks(o: Order) {
  const parts = o.waits.flatMap((w) => (w.kind === "part" ? [{ i: itemOf(w.item), short: w.short, buy: w.short - w.coming }] : []));
  const buy = parts.filter((p) => !p.i.made && p.buy > 1e-6).map((p) => ({ ...p, packs: Math.ceil(p.buy / p.i.pack - 1e-6) }));
  return {
    buy,
    now: buy.filter((p) => p.i.released),
    cost: buy.reduce((t, p) => t + (p.i.price ?? 0) * p.packs, 0),
    unknown: unpricedOf(buy.map((p) => p.i)),
    coming: parts.filter((p) => !p.i.made && p.buy <= 1e-6),
    make: parts.filter((p) => p.i.made),
    orders: o.waits.flatMap((w) => (w.kind === "order" ? [orderOf(w.order)] : [])),
    holds: o.waits.flatMap((w) => (w.kind === "hold" ? [w.text] : [])),
    gone: o.waits.flatMap((w) => (w.kind === "missing" ? [w.key] : [])),
  };
}

const priced = (cost: number, unknown: { unpriced: number; foreign: number }) => (cost > 0 || unknowns(unknown) ? sum(cost, unknowns(unknown)) : "");

function waitsShort(o: Order): string {
  const { buy, coming, make, orders: after, holds, gone } = lacks(o);
  const first = after.map((a) => orderNumber(a.number));
  return [gone.length && "something that isn't in the list", holds.length && "a design", first.length > 3 ? plural(first.length, "order") : first.join(", "), make.length && `${make.length} to make`, buy.length && `${buy.length} to buy`, o.no_source.length && `${o.no_source.length} without a source`, coming.length && `${coming.length} on the way`].filter(Boolean).join(", ");
}

// ------------------------------------------------------------------ pages

function next(): Html {
  const all = [...orders.values()].filter((o) => !o.dropped);
  const is = (s: Status) => all.filter((o) => o.status === s);
  const { spent_complete, to_spend_complete } = state.money;
  // Orders that nothing but shopping holds up, with nothing on the list that has to wait.
  const wanted = is("waiting").flatMap((o) => {
    about(o.name);
    const l = lacks(o);
    return l.buy.length && l.now.length === l.buy.length && !l.make.length && !l.orders.length && !l.holds.length && !l.gone.length ? [{ o, l }] : [];
  });
  const holds = is("waiting").filter((o) => o.hold);
  const { spent, to_spend, unpriced, foreign, undesigned, paid_unknown } = state.money;
  const made = (o: Order) => (o.item ? items.get(o.item) : undefined);
  const row = (o: Order, more: Value) => html`<li data-order="${o.key}">${thumb(made(o))}<span class="grow">${orderLink(o)}</span><span class="muted">${more}</span></li>`;
  const lost = !state.folder && state.items.some((i) => i.models.some((m) => m.id === null));
  return html`
    ${saved?.fresh && (saved.state === "empty" || saved.state === "off") && html`<p class="notice"><span class="grow">Have you used JobView before? Get back what you recorded from your backup.</span><button class="small" data-backup>Find the backup…</button></p>`}
    ${lost && html`<p class="notice"><span class="grow">Tell JobView where the project's files are to see its parts in 3D.</span><button class="small" data-folder>Choose the folder…</button></p>`}
    ${state.offer && html`<p class="notice"><span class="grow">${state.offer.refused ? "You kept your own list. This JobView's built-in plan is a newer one." : "This JobView comes with a newer plan. Your list hasn't changed."}</span><button class="small" data-plan>See what differs…</button></p>`}
    <dl class="totals">
      <div><dt>Works orders done</dt><dd>${is("done").length} of ${all.length}</dd></div>
      <div><dt>Spent</dt><dd>${!spent_complete && atLeast}${money(spent)}</dd><p class="${!spent_complete && "part-of"}">${paid_unknown > 0 && `+ ${plural(paid_unknown, "purchase")} without an amount`}</p></div>
      <div><dt>Still to buy</dt><dd>${!to_spend_complete && atLeast}${money(to_spend)}</dd><p class="${!to_spend_complete && "part-of"}">${!to_spend_complete && "+ "}${and(unpriced > 0 && html`<button class="link away" data-filter="unpriced">${plural(unpriced, "part")} without a price</button>`, foreign > 0 && `${plural(foreign, "part")} not priced in pounds`, undesigned > 0 && `${plural(undesigned, "order")} not designed`)}</p>${state.no_source > 0 && html`<p><button class="link away" data-filter="unsourced">${plural(state.no_source, "part")} without a source</button></p>`}</div>
    </dl>
    <div class="cols">
      <div class="col">
        ${is("started").length > 0 && card("In progress", html`<ul class="rows">${is("started").map((o) => row(o, `${o.ticked.filter(Boolean).length} of ${plural(o.steps.length, "step")}`))}</ul>`)}
        ${card("Ready to start", is("ready").length ? html`<ul class="rows">${is("ready").map((o) => row(o, o.stage))}</ul>` : none("Nothing. Everything left waits for parts or other orders."))}
        ${holds.length > 0 && card("Not designed yet", html`<ul class="rows">${holds.map((o) => html`<li data-order="${o.key}"><span class="grow">${orderLink(o)}<br /><span class="muted">${o.hold}</span></span></li>`)}</ul>`)}
      </div>
      <div class="col">
        ${deliveries()}
        ${newCommits()}
        ${card("Buy next", wanted.length ? html`<ul class="rows">${wanted.map(({ o, l }) => row(o, `${plural(l.buy.length, "part")}, ${priced(l.cost, l.unknown)}`))}</ul>` : none("Nothing right now."), html`<span class="plain">All that these orders lack</span>`)}
      </div>
    </div>`;
}

/** In front of a total that isn't complete. */
const atLeast = html`<small>at least </small>`;

const commitRow = ({ id, on, subject }: Repo["commits"][number]) => html`<li><span class="grow">${repo?.repo ? html`<button class="link" data-url="https://github.com/${repo.repo}/commit/${id}" title="${subject}">${subject}</button>` : subject}</span><span class="muted">${day(on)}</span></li>`;

/** What has changed in the project since the list was made. */
const newCommits = (): Value => !!repo?.newer && card("New in the project since the plan", html`<ul class="rows commits">${repo.commits.slice(0, 5).map(commitRow)}</ul>`, repo.newer > 5 && html`<button class="link" data-project>All ${repo.newer}…</button>`);

/** What is on its way, by shop and day. */
function deliveries(): Html[] {
  const by = Map.groupBy(state.purchases.filter((p) => !p.arrived_on), (p) => `${p.supplier}\n${p.ordered_on}`);
  return [...by.values()].map((of) => about(items.get(of[0]!.item)?.name ?? of[0]!.item) ?? card(`On its way: ${of[0]!.supplier || "shop not noted"}, ${day(of[0]!.ordered_on)}`, html`<ul class="rows">${of.map((p) => {
    const i = items.get(p.item);
    if (!i) return html`<li><span class="grow bad">${p.item}: not in the parts list</span></li>`;
    return html`<li data-item="${i.key}">${thumb(i)}<span class="grow">${itemLink(i)}</span><span class="muted">${amount(p.qty, i.unit)}</span><button class="small" data-arrive="${p.id}">Arrived</button></li>`;
  })}</ul>`, of.length > 1 && html`<button class="small" data-arrive="${of.map((p) => p.id).join(" ")}">All ${of.length} arrived</button>`));
}

const found = (...text: string[]) => text.join(" ").toLowerCase().includes(search.trim().toLowerCase());

const choice = (name: string, value: string, options: [string, string][], now: string) =>
  html`<div class="group" role="group" aria-label="${name}">${options.map(([k, text]) => html`<button data-${value}="${k}" aria-pressed="${String(now === k)}">${text}</button>`)}</div>`;

/** What the toolbar has for each page. */
function toolbar(): Html {
  const save = html`<button data-export title="Save this list as a spreadsheet (⇧⌘E)">Spreadsheet…</button>`;
  if (page === "orders") return html`${choice("Show", "filter", [["all", "All"], ["ready", "Ready"], ["started", "Started"], ["waiting", "Waiting"], ["done", "Done"]], filter.orders!)}<button data-edit-order="" title="Add a works order (⇧⌘N)">Add…</button>${save}`;
  if (page === "bom") return save;
  if (page !== "buying") return html``;
  return html`${choice("Show", "filter", [["buy", "To buy"], ["ticked", "Ticked"], ["way", "On its way"], ["here", "Here"], ["unpriced", "No price"], ["unsourced", "No source"], ["all", "All"]], filter.buying!)}
    ${choice("Sort by", "by", [["kind", "By kind"], ["shop", "By shop"]], byShop ? "shop" : "kind")}
    <button data-edit-part="" title="Add a part to buy (⌘N)">Add…</button>${save}<button class="primary" data-record ${!basket.size && html`disabled`} title="Record the ticked parts as bought (⌘B)">Record purchases…</button>${basket.size > 0 && html`<button data-untick>Untick ${basket.size}</button>`}`;
}

const shownOrders = () => [...orders.values()].filter((o) => (filter.orders === "all" || o.status === filter.orders) && found(orderNumber(o.number), o.name, o.stage));

function ordersList(): Html {
  const shown = shownOrders();
  if (!shown.length) return none("None.");
  return html`${state.stages.map((s, n) => {
    const of = shown.filter((o) => o.stage === s);
    return of.length > 0 && html`<div id="stage-${n}"><div class="head"><span>${s}</span></div><ul class="order-list">${of.map((o) => html`<li data-order="${o.key}" class="${openOrder === o.key && "on"}" aria-current="${String(openOrder === o.key)}">
      <span class="dot ${o.status}" title="${STATUS[o.status]}"></span><span class="number">${orderNumber(o.number)}</span><span class="grow"><span class="name">${o.name}</span><span class="muted name">${o.dropped ? "no longer in the plan" : o.status === "waiting" ? `Waits for ${waitsShort(o)}` : STATUS[o.status]}</span></span></li>`)}</ul></div>`;
  })}`;
}

function shownItems(): Item[] {
  const pick: Record<string, (i: Item) => boolean> = {
    buy: (i) => i.packs_to_buy > 0,
    ticked: (i) => basket.has(i.key),
    way: (i) => coming(i) > 0,
    here: (i) => i.arrived > 0,
    unpriced: (i) => i.packs_to_buy > 0 && i.price === null && !isForeign(i),
    unsourced: (i) => i.no_source,
    all: () => true,
  };
  return state.items.filter((i) => !i.made && pick[filter.buying!]!(i) && found(i.name, i.mpn, i.supplier, i.category));
}

const total = (of: Item[]) => priced(of.reduce((t, i) => t + (i.price ?? 0) * i.packs_to_buy, 0), unpricedOf(of.filter((i) => i.packs_to_buy > 0)));

function buyingPage(): Html {
  const view = filter.buying!;
  const shown = shownItems();
  if (view === "way") return html`<div class="col">${shown.length ? deliveries() : none("Nothing is on its way.")}</div>`;
  if (!shown.length) return none(view === "ticked" ? "Nothing is ticked. Tick what you bought to record it together." : "None.");
  const dash = html`<span class="muted">–</span>`;
  const row = (i: Item) => about(i.name) ?? html`<tr data-item="${i.key}" class="${selected === i.key && "on"}" aria-selected="${String(selected === i.key)}">
    <td class="tick"><input type="checkbox" data-tick="${i.key}" tabindex="-1" aria-label="Tick ${i.name}" ${basket.has(i.key) && html`checked`} /></td>
    <td><div class="named">${thumb(i)}<span class="name" title="${i.name}">${i.name}</span>${i.retired ? html`<span class="badge">${retiredText(i)}</span>` : i.dropped ? html`<span class="badge">not in the plan</span>` : !i.released && i.packs_to_buy > 0 && html`<span class="badge started" title="Don't order it before this is done">after ${gateName(i)}</span>`}${sourceBadge(i)}</div></td>
    <td class="muted name">${byShop ? i.category : i.supplier}</td>
    <td class="n">${amount(i.needed, i.unit)}</td><td class="n">${i.arrived ? amount(i.arrived, i.unit) : dash}</td>
    <td class="n">${i.packs_to_buy ? packs(i, i.packs_to_buy) : dash}</td>
    <td class="n">${view === "unpriced" ? html`<input data-price="${i.key}" inputmode="decimal" placeholder="${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`}" aria-label="Price of ${i.name}, £" />` : isForeign(i) ? html`<span title="Not in pounds, so not in the totals">${quote(i.sources[0]!)}</span>` : i.price === null ? dash : money(i.price)}</td>
    <td class="n">${i.price !== null && i.packs_to_buy > 0 && money(i.price * i.packs_to_buy)}</td></tr>`;
  const groups = [...Map.groupBy(shown, (i) => (byShop ? i.supplier || "Shop not chosen" : i.category))];
  return html`<table class="pick"><thead><tr><th class="tick"></th><th>Part</th><th class="shop">${byShop ? "Kind" : "Shop"}</th><th class="n q">Needed</th><th class="n q">Here</th><th class="n q">To buy</th><th class="n p">Price</th><th class="n p">Cost</th></tr></thead>
    ${groups.map(([name, of]) => html`<tbody><tr class="part-head"><td class="tick"><input type="checkbox" data-tick-all="${of.map((i) => i.key).join("\n")}" tabindex="-1" aria-label="Tick all of ${name}" ${of.every((i) => basket.has(i.key)) && html`checked`} /></td><td colspan="2">${name}</td><td colspan="5" class="n">${total(of)}</td></tr>${of.map(row)}</tbody>`)}</table>`;
}

/** The order that must be done before a part is bought. */
function gateName(i: Item): string {
  const gate = orders.get(i.gate!);
  return gate ? orderNumber(gate.number) : `${i.gate}, which isn't there`;
}

const retiredText = (i: Item) => (i.replaced_by ? "replaced" : "not needed");
const packs = (i: Item, n: number) => (i.pack === 1 ? amount(n, i.unit) : `${amount(n)} × ${amount(i.pack, i.unit)}`);

function bomPage(): Html {
  const children = Map.groupBy(state.lines, (l) => l.parent);
  // A search opens the way to what it finds.
  const hits = new Map<string, boolean>();
  const hit = (key: string): boolean => {
    if (!hits.has(key)) hits.set(key, found(items.get(key)?.name ?? key, items.get(key)?.mpn ?? "") || (children.get(key) ?? []).some((l) => hit(l.child)));
    return hits.get(key)!;
  };
  const rows = (key: string, qty: number, all: number, level: number, path: string): Html[] => {
    if (search && !hit(key)) return [];
    const i = items.get(key);
    // Named here too, and not only at the top: this is where it is missing.
    if (!i) return [html`<tr><td style="padding-left:${level * 18 + 6}px"><div class="named"><span class="twist"></span><span class="name bad">${key}: not in the parts list</span></div></td><td class="n">${amount(qty)}</td><td class="n">${amount(all)}</td><td class="n cost muted">unknown</td></tr>`];
    about(i.name);
    const inside = children.get(key) ?? [];
    const here = `${path}/${key}`;
    const wide = search ? !shut.has(here) : open.has(here);
    return [
      html`<tr data-item="${key}" data-spot="${here}" class="${(spot ? spot === here : selected === key) && "on"}"><td style="padding-left:${level * 18 + 6}px"><div class="named">${inside.length ? html`<button class="twist" tabindex="-1" data-open="${here}" aria-expanded="${String(wide)}" aria-label="Parts of ${i.name}"></button>` : html`<span class="twist"></span>`}${thumb(i)}<span class="name" title="${i.name}">${i.name}</span></div></td><td class="n">${amount(qty, i.unit)}</td><td class="n">${amount(all, i.unit)}</td><td class="n cost">${costText(i, all)}</td></tr>`,
      ...(wide ? inside.flatMap((l) => rows(l.child, l.qty, all * l.qty, level + 1, here)) : []),
    ];
  };
  const part = (name: string, of: string[]) => {
    const body = of.flatMap((k) => rows(k, 1, 1, 0, ""));
    return body.length > 0 && html`<tbody><tr class="part-head"><td colspan="4">${name}</td></tr>${body}</tbody>`;
  };
  const parts = [part("The station", [state.root]), part("Trial pieces", state.items.filter((i) => i.trial).map((i) => i.key))];
  if (!parts.some(Boolean)) return none("None.");
  return html`<table class="pick bom"><thead><tr><th>Part</th><th class="n q">Quantity</th><th class="n q">In all</th><th class="n c">Cost</th></tr></thead>${parts}</table>`;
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
      ${add}<button class="small" data-replace-model="${i.key}" data-n="${n}">Replace…</button><button class="small" data-remove-model="${i.key}" data-n="${n}">${removing === `${i.key}\n${m.id ?? m.name}` ? "Really remove it?" : "Remove"}</button>
    </div></div>`;
}

function missing(o: Order): Value {
  if (!o.waits.length) return "";
  const l = lacks(o);
  const line = (what: Value, more: Value) => html`<p><span>${what}</span><span class="muted">${more}</span></p>`;
  const list = (of: { i: Item; short: number }[]) => html`<ul class="rows">${of.map(({ i, short }) => html`<li>${thumb(i)}<span class="grow">${itemLink(i)} ${sourceBadge(i)}</span><span class="muted">${amount(short, i.unit)} short</span></li>`)}</ul>`;
  const parts = [...l.make, ...l.buy, ...l.coming];
  return card("Waits for", html`<div class="pad missing">
      ${l.gone.map((k) => html`<p class="bad">${k}: not in the list</p>`)}
      ${l.holds.map((h) => html`<p>${h}</p>`)}
      ${l.orders.map((a) => html`<p>${orderLink(a)}${badge(a.status)}</p>`)}
      ${l.make.length > 0 && line(`${plural(l.make.length, "part")} to make`, `${l.make.filter(({ i }) => makers(i.key).some((m) => m.status === "ready")).length} ready to start`)}
      ${l.coming.length > 0 && line(`${plural(l.coming.length, "part")} on the way`, "")}
      ${l.buy.length > 0 && line(`${plural(l.buy.length, "part")} to buy`, priced(l.cost, l.unknown))}
      ${o.no_source.length > 0 && line(`${plural(o.no_source.length, "part")} without a source`, "no shop and no link")}
      ${l.now.length > 0 && html`<div class="actions"><button data-tick-order="${o.key}">Tick ${l.now.length === 1 ? "it" : `these ${l.now.length}`} in Buying</button>${l.now.length < l.buy.length && html`<span class="muted">${l.buy.length - l.now.length} can't be ordered yet</span>`}</div>`}
    </div>${parts.length > 0 && html`<details ${opened.has(o.key) && html`open`} data-details="${o.key}"><summary>Show ${plural(parts.length, "part")}</summary>${list(parts)}</details>`}`);
}
const opened = new Set<string>();

function orderPage(o: Order): Html {
  about(`${orderNumber(o.number)} ${o.name}`);
  const parts = [...Object.entries(o.parts).map(([k, q]) => [k, q, true] as const), ...Object.entries(o.needs).map(([k, q]) => [k, q, false] as const)];
  const later = [...orders.values()].filter((l) => l.after.includes(o.key) || (o.item && l.parts[o.item]));
  const gates = state.items.filter((i) => i.gate === o.key);
  const taken = o.status === "started" || o.status === "done";
  const left = o.ticked.filter((t) => !t).length;
  const item = o.item && items.get(o.item);
  return html`
    <header class="doc"><div class="grow"><h1><span class="number">${orderNumber(o.number)}</span> ${o.name}</h1><p class="muted">${badge(o.status)} ${o.stage}${o.started_on && ` · started ${day(o.started_on)}`}${o.done_on && ` · done ${day(o.done_on)}`}${o.status === "started" && left > 0 && ` · ${plural(left, "step")} to go`}</p></div>
      ${taken && html`<button data-do="reopen">Back to not started</button>`}
      <button data-edit-order="${o.key}">Change…</button>${!taken && html`<button data-remove-order="${o.key}">Remove…</button>`}
      ${o.status === "ready" && html`<button class="primary" data-do="start">Start</button>`}
      ${o.status === "started" && html`<button class="primary" data-do="finish" ${left > 0 && html`disabled`}>Finish</button>`}</header>
    ${o.note && html`<p class="notice">${o.note}</p>`}
    <div class="cols order">
      <div class="col">
        ${card("Steps", html`<ol class="steps">${o.steps.map((s, n) => html`<li><label><input type="checkbox" data-step="${n}" ${o.ticked[n] && html`checked`} ${o.status !== "started" && html`disabled`} /><span>${prose(s)}</span></label></li>`)}</ol>`, html`<span class="plain">${taken ? `${o.steps.length - left} of ${o.steps.length}` : "Start the order to tick them"}</span>`)}
        ${card("Notes", html`<div class="pad"><textarea id="note" rows="3" aria-label="Notes" placeholder="Measurements, problems, changes">${o.my_note}</textarea></div>`)}
        ${(later.length > 0 || gates.length > 0) && card("Opens the way to", html`<ul class="rows">${later.map((l) => html`<li><span class="grow">${orderLink(l)}</span>${badge(l.status)}</li>`)}${gates.length > 6 ? html`<li>Buying ${plural(gates.length, "part")}</li>` : gates.map((i) => html`<li><span>Buying: ${itemLink(i)}</span></li>`)}</ul>`)}
        <p class="muted foot">${o.source && html`File: <code>${o.source}</code><br />`}${issueLink(o.issue)}</p>
      </div>
      <div class="col">
        ${item && modelCard(item)}
        ${missing(o)}
        ${(parts.length > 0 || !taken) && card("Parts", !parts.length ? none("It takes none.") : html`<table><thead><tr><th>Part</th><th class="n">Needs</th><th class="n">${taken ? "" : "Here"}</th></tr></thead><tbody>${parts.map(([k, q, used]) => {
          const i = items.get(k);
          if (!i) return html`<tr><td class="bad">${k}: not in the parts list</td><td class="n">${amount(q)}</td><td></td></tr>`;
          const here = used ? i.free : i.arrived;
          return html`<tr><td><div class="named">${thumb(i)}<span>${itemLink(i)}${!used && html` <span class="muted">not used up</span>`} ${!taken && sourceBadge(i)}</span></div></td><td class="n">${amount(q, i.unit)}</td><td class="n ${!taken && here < q - 1e-6 && "bad"}">${!taken && amount(here, i.unit)}</td></tr>`;
        })}</tbody></table>`, !taken && html`<button class="small" data-edit-parts="${o.key}">Change…</button>`)}
      </div>
    </div>`;
}

const nothing = html`<div class="head"><span>Details</span></div><p class="pad muted">Click a part to see it.</p>`;

function itemDetail(i: Item): Html {
  about(i.name);
  const uses = [...orders.values()].filter((o) => o.parts[i.key] || o.needs[i.key]);
  const bought = state.purchases.filter((p) => p.item === i.key);
  return html`
    <header><div><p class="muted">${i.category}</p><h2>${i.name}</h2></div>${!docked() && html`<button class="icon" data-close aria-label="Close">✕</button>`}</header>
    ${modelCard(i)}
    ${i.retired && html`<p class="note">${i.replaced_by && items.has(i.replaced_by) ? html`Replaced by ${itemLink(items.get(i.replaced_by)!)}.` : "Not needed any more."}${i.bought > 0 && " What you bought of it stays recorded."}</p>`}
    <div class="actions edits"><button class="small" data-edit-part="${i.key}">Change…</button>${i.key !== state.root && html`<button class="small" data-retire="${i.key}">${i.retired ? "Bring back…" : "Retire…"}</button>`}</div>
    <dl class="facts">
      ${i.mpn && html`<div><dt>Part number</dt><dd>${i.mpn}</dd></div>`}
      ${!i.dropped && !i.retired && html`<div><dt>Needed</dt><dd>${amount(i.needed || (i.trial || i.key === state.root ? 1 : 0), i.unit)}</dd></div>`}
      <div><dt>${i.made ? "Made and free" : "Here and free"}</dt><dd>${amount(i.free, i.unit)}</dd></div>
      ${coming(i) > 0 && html`<div><dt>On its way</dt><dd>${amount(coming(i), i.unit)}</dd></div>`}
      ${i.made && html`<div><dt>Cost of one</dt><dd>${costText(i)}</dd></div>`}
    </dl>
    ${i.note && html`<p class="note">${i.note}</p>`}
    ${i.made && html`<section><div class="head"><span>Made by</span></div><ul class="rows">${makers(i.key).map((o) => html`<li><span class="grow">${orderLink(o)}</span>${badge(o.status)}</li>`)}</ul></section>`}
    ${!i.made && !i.released && i.packs_to_buy > 0 && html`<p class="note warn">Don't order yet. First finish ${orders.has(i.gate!) ? orderLink(orderOf(i.gate!)) : gateName(i)}.</p>`}
    ${!i.made && html`
      ${sourcesSection(i)}
      <section><div class="head"><span>Record a purchase</span></div><form id="buy">
        <label>${i.pack === 1 ? "How many" : `Packs of ${amount(i.pack, i.unit)}`} <input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" /></label>
        <label>Paid in all, £ <input name="paid" inputmode="decimal" placeholder="unknown" /></label>
        <label>Date <input name="date" type="date" required value="${today()}" /></label>
        <label class="check"><input name="arrived" type="checkbox" /> It's already here</label>
        <p class="actions"><button class="primary">Record it</button><span class="muted">This only notes it. It orders nothing.</span></p>
      </form></section>`}
    ${bought.length > 0 && html`<section><div class="head"><span>Bought</span></div><ul class="rows">${bought.map((p) => html`<li><span class="grow">${amount(p.qty, i.unit)}, ${p.paid === null ? "amount unknown" : money(p.paid)}<br /><span class="muted">${day(p.ordered_on)}${p.arrived_on ? ` · arrived ${day(p.arrived_on)}` : ""}</span></span>
      <span>${!p.arrived_on && html`<button class="small" data-arrive="${p.id}">It arrived</button> `}<button class="small" data-unbuy="${p.id}">Remove</button></span></li>`)}</ul></section>`}
    ${uses.length > 0 && html`<section><div class="head"><span>Used in</span></div><ul class="rows">${uses.map((o) => html`<li><span class="grow">${orderLink(o)}</span><span class="muted">${amount(o.parts[i.key] ?? o.needs[i.key]!, i.unit)}</span>${(o.status === "waiting" || o.status === "ready") && html`<button class="small" data-edit-parts="${o.key}" title="Change how many it takes">Change…</button>`}</li>`)}</ul></section>`}
    <p class="muted foot">${issueLink(i.issue)}</p>`;
}

const CURRENCIES = ["GBP", "EUR", "USD", "AUD", "CAD", "CHF", "CNY", "JPY"];

/** Where to buy a part: its sources, and one of them in a form. */
function sourcesSection(i: Item): Html {
  const at = editing?.item === i.key ? editing.source : undefined;
  const now = at === "new" ? undefined : (i.sources.find((s) => s.id === at) ?? i.sources[0]);
  const first = i.sources[0];
  const { shop = "", url = "", price = null, currency = "GBP", checked_on = "" } = now ?? {};
  const says = {
    no_shop: html`<p class="note ${i.no_source && "warn"}">No shop and no link yet.</p>`,
    nothing_found: i.searched && html`<p class="note ${i.no_source && "warn"}">Searched on ${day(i.searched.on)}, nothing found.${i.searched.note && html`<br />${i.searched.note}`}</p>`,
    no_link: html`<p class="muted">A shop, but no link yet.</p>`,
    found: "",
  }[i.sourcing!];
  return html`<section><div class="head"><span>${i.sources.length > 1 ? "Sources" : "Source"}</span>${first && now && html`<button class="small" data-source="new">Add another</button>`}</div>
    ${says}
    ${i.sources.length > 1 && html`<ul class="rows sources">${i.sources.map((s) => html`<li><button class="link grow" data-source="${s.id}" aria-pressed="${String(s === now)}">${s.shop || "Shop not named"}<br /><span class="muted">${quote(s)}${s === first && " · buying from this one"}</span></button>${s !== first && html`<button class="small" data-prefer="${s.id}">Buy from this one</button>`}</li>`)}</ul>`}
    <form id="source" data-id="${now?.id ?? ""}">
      <label class="wide">Shop <input name="shop" value="${shop}" /></label>
      <label>Price ${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`} <input name="price" inputmode="decimal" value="${price ?? ""}" placeholder="unknown" /></label>
      <label>Currency <select name="currency">${[...new Set([...CURRENCIES, currency])].map((c) => html`<option ${c === currency && "selected"}>${c}</option>`)}</select></label>
      <label class="wide">Link <input name="url" type="url" value="${url}" placeholder="https://" /></label>
      <p class="actions"><button>${now ? "Save source" : "Add source"}</button>${!now && first && html`<button type="button" data-source="${first.id}">Cancel</button>`}${now && html`<button type="button" data-remove-source="${now.id}">Remove</button>`}${url && html`<button type="button" class="link away" data-url="${url}">Open the shop's page</button>`}${checked_on && html`<span class="muted">Checked ${day(checked_on)}</span>`}</p>
      ${price !== null && currency !== "GBP" && html`<p class="muted wide">As quoted. It isn't converted, and it isn't in the totals.</p>`}
    </form>
    ${i.sourcing === "nothing_found" && html`<p class="actions"><button class="small" data-search-again>Take that note back</button></p>`}
    ${i.sourcing === "no_shop" && (searching === i.key
      ? html`<form id="searched"><label class="wide">Where did you search? <input name="note" /></label><p class="actions"><button>Note it</button><button type="button" data-searched="">Cancel</button></p></form>`
      : html`<p class="actions"><button class="small" data-searched="${i.key}">Searched, nothing found…</button></p>`)}
  </section>`;
}

// ------------------------------------------------------------------ recording purchases

function openRecord(): void {
  if (!basket.size) return say("Tick what you bought first, in Buying.");
  const shops = Map.groupBy([...basket].map((k) => itemOf(k)), (i) => i.supplier);
  const early = [...basket].filter((k) => !itemOf(k).released).length;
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
  $("record-sum").textContent = `In all: ${sum(paid.reduce<number>((t, p) => t + (p || 0), 0), blank ? `${blank} without an amount` : "")}.`;
}

async function saveRecord(form: HTMLFormElement): Promise<void> {
  const data = new FormData(form);
  const bought = lines().map((l) => ({
    item: l.item,
    packs: Number(l.packs.value),
    paid: readMoney(l.paid.value),
    supplier: l.row.dataset.shop ? String(data.get(l.row.dataset.shop) ?? "").trim() : itemOf(l.item).supplier,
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

/** The details have a fixed place beside these lists. */
const docked = () => page === "buying" || page === "bom";

function draw(): void {
  for (const k of basket) if (!items.has(k)) basket.delete(k);
  if (openOrder && !orders.has(openOrder)) openOrder = null;
  if (page === "orders") openOrder ??= (shownOrders().find((o) => o.status === "started") ?? shownOrders().find((o) => o.status === "ready") ?? shownOrders()[0])?.key ?? null;
  drawNav();
  drawTools();
  drawList();
  drawMain();
  drawDetail();
}

/** Every pane by itself: one that fails says so in its own place, and the others are still drawn. */
const drawn = (name: string, draw: () => Html) => screen(name, draw, api.log);
const pageName = () => PAGES.find(([k]) => k === page)![1];

function drawTools(): void {
  tools.innerHTML = toolbar().text;
  $<HTMLButtonElement>("back").disabled = !past.length;
  searchBox.hidden = page === "next";
  if (searchBox.value !== search) searchBox.value = search;
}

function drawNav(): void {
  const all = [...orders.values()].filter((o) => !o.dropped);
  const count: Record<string, number> = { orders: all.filter((o) => o.status === "ready" || o.status === "started").length, buying: state.items.filter((i) => i.packs_to_buy > 0).length };
  nav.innerHTML = drawn("The list of pages", () => html`<div class="head"><span>${state.name}</span></div>
    <ul>${PAGES.map(([k, name]) => html`<li><button data-page="${k}" title="${name}" ${page === k && html`aria-current="page"`}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[k]}"/></svg><span class="grow">${name}</span>${count[k] ? html`<span class="count">${count[k]}</span>` : ""}</button></li>`)}</ul>
    <div class="head"><span>Progress</span></div>
    <ul class="stages">${state.stages.map((s) => {
      const of = all.filter((o) => o.stage === s);
      const n = (x: Status) => of.filter((o) => o.status === x).length;
      const parts = (["done", "started", "ready", "waiting"] as const).filter((x) => n(x));
      return html`<li><button data-stage="${s}" title="${parts.map((x) => `${n(x)} ${x}`).join(", ")}"><span class="grow">${s}</span><span class="muted">${n("done")}/${of.length}</span><span class="bar">${parts.map((x) => html`<i class="${x}" style="flex:${n(x)}"></i>`)}</span></button></li>`;
    })}</ul>`).text;
}

/** Keeps the list where it was scrolled to. */
function fill(where: HTMLElement, what: Html): void {
  const at = [where, ...where.querySelectorAll(".col")].map((e) => e.scrollTop);
  where.innerHTML = what.text;
  [where, ...where.querySelectorAll(".col")].forEach((e, n) => (e.scrollTop = at[n] ?? 0));
}

function drawList(): void {
  list.hidden = page !== "orders";
  fill(list, list.hidden ? html`` : drawn("The list of works orders", ordersList));
}

function drawMain(): void {
  const order = openOrder && orders.get(openOrder);
  const what = () => (page === "orders" ? (order ? orderPage(order) : none("No works order is chosen.")) : { next, buying: buyingPage, bom: bomPage }[page]!());
  main.className = page;
  fill(main, html`${problemsNotice()}${drawn(pageName(), what)}`);
  try {
    place(main);
    fillThumbs(items);
  } catch (e) {
    // The pictures: the page is there without them.
    api.log(`The pictures can't be shown. ${e}`);
  }
  try {
    drawStatus();
  } catch (e) {
    status.textContent = "";
    api.log(`The status bar can't be shown. ${e}`);
  }
}

/** On every page, since the figures on any of them may be wrong. */
function problemsNotice(): Value {
  const [first, ...rest] = state.problems;
  return first && html`<p class="notice wrong" role="alert"><span class="grow">${prose(first.text)}${rest.length > 0 && ` And ${plural(rest.length, "more problem")}.`}</span><button class="small" data-problems>What to do…</button></p>`;
}

function drawStatus(): void {
  const { spent, to_spend, unpriced, foreign, undesigned, paid_unknown } = state.money;
  const all = [...orders.values()].filter((o) => !o.dropped);
  const left = {
    next: () => "",
    orders: () => `${plural(shownOrders().length, "works order")}, ${all.filter((o) => o.status === "done").length} of ${all.length} done`,
    buying: () => {
      const shown = shownItems();
      const ticked = [...basket].map((k) => itemOf(k));
      const cost = (of: Item[]) => (total(of) ? `: ${total(of)}` : "");
      return `${plural(shown.length, "part")}${cost(shown)}${ticked.length ? `  ·  ${ticked.length} ticked${cost(ticked)}` : ""}${filter.buying === "unpriced" ? "  ·  Write a price and press Tab for the next one" : ""}`;
    },
    bom: () => "Costs are for what is used: part of a reel counts as part of its price",
  }[page]!();
  const [text, bad] = backupText();
  status.innerHTML = html`<span class="grow">${left || `Spent ${sum(spent, paid_unknown ? `${plural(paid_unknown, "purchase")} without an amount` : "")}, still to buy ${sum(to_spend, unknowns({ unpriced, foreign, undesigned }))}`}</span>
    ${edit.waits() > 0 && html`<button class="link waiting" data-waiting title="See them, and make them together">${plural(edit.waits(), "change")} not made yet</button>`}<button class="link" data-project title="The project's folder and its repository">${state.folder ? `Project: ${state.folder.split(/[\\/]/).pop()}` : "Project: no folder chosen"}${!!repo?.newer && `, ${plural(repo.newer, "new commit")}`}</button><button class="link ${bad && "bad"}" data-backup title="Backup and restore">${text}</button><span title="The version of the project that the quantities are from">Plan ${state.commit}</span>${!api.hasMenu() && html`<button class="link" data-history>History</button><button class="link" data-log>Error log</button><button class="link" data-claude>Claude Code</button><button class="link" data-updates>Check for updates</button>`}`.text;
}

function backupText(): [string, boolean] {
  switch (saved?.state) {
    case "saved": if (saved.upload_error) return ["Backup isn't reaching iCloud", true];
      if (saved.uploaded === false) return ["Backup: uploading…", false];
      return [`Backed up ${when(saved.at)}`, false];
    case "empty": return ["Backup: nothing to save yet", false];
    case "off": return ["No backup", true];
    case "found": return ["Backup: choose which to keep", true];
    case "failed": return ["Backup failed", true];
    default: return ["Backup: checking…", false];
  }
}

/** `2026-12-23 14:05` as `14:05` today, else `23 Dec 2026, 14:05`. */
function when(at: string | null): string {
  if (!at) return "";
  const [day, time] = at.split(" ");
  return day === today() ? time! : `${dayName(day!)}, ${time}`;
}
const dayName = (day: string) => new Date(`${day}T12:00`).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });

const GOOGLE = "google-drive:";
function placeName(path: string): string {
  if (path === GOOGLE) return "Google Drive ▸ JobView";
  const cloud = path.split("/com~apple~CloudDocs/")[1];
  return cloud ? `iCloud Drive ▸ ${cloud.replaceAll("/", " ▸ ")}` : path;
}

function versionName(file: string): string {
  const [, day, time, replaced] = /^jobview-(\d{4}-\d\d-\d\d)(?:-(\d{4})\d*)?(-replaced)?/.exec(file) ?? [];
  return !day ? file : `${dayName(day)}${time ? `, ${time.slice(0, 2)}:${time.slice(2)}` : ""}${replaced ? " (replaced)" : ""}`;
}

/** Looks how the backup stands. Asks at once if the database here is new and there is a backup. */
async function lookAtBackup(): Promise<void> {
  const before = saved?.state;
  saved = await api.backup();
  if (page === "next") drawMain();
  else drawStatus();
  if (backupBox.open) drawBackup();
  else if (saved.state === "found" && before !== "found" && (saved.fresh || saved.damaged) && !record.open) showBackup();
}

async function openBackup(): Promise<void> {
  await lookAtBackup();
  if (!backupBox.open) showBackup();
}

function showBackup(): void {
  drawBackup();
  backupBox.showModal();
}

function drawBackup(): void {
  const s = saved!;
  const { holds } = s;
  const what = holds && [plural(holds.done, "finished order"), plural(holds.started, "started order"), plural(holds.purchases, "purchase"), plural(holds.prices, "shop or price", "shops and prices"), plural(holds.models, "model file")].filter((t) => !t.startsWith("0 ")).join(", ");
  const found = s.state === "found";
  const chosen = backupBox.querySelector<HTMLSelectElement>("select")?.value ?? "";
  backupBox.innerHTML = html`<form><h2 id="backup-title">${found && s.fresh ? "Restore your backup?" : "Backup"}</h2>
    ${s.damaged && html`<p class="note warn">The database couldn't be read. It was moved to ${s.damaged}.</p>`}
    ${found && html`<p>${s.fresh ? "Nothing is recorded on this computer, and there is a backup" : "The backup isn't from the database on this computer. It is"} from ${when(s.at)}${what && html`: ${what}`}.</p>
      ${!s.fresh && html`<p class="muted">Nothing is saved until you choose. Whichever you don't choose is kept as well.</p>`}`}
    ${s.state === "saved" && html`<p>Everything you recorded was saved at ${when(s.at)}${s.uploaded ? `, and ${s.folder === GOOGLE ? "Google Drive" : "iCloud"} has it` : ""}. Changes are saved within seconds.</p>
      ${s.upload_error ? html`<p class="note warn">It is only on this computer so far: iCloud isn't taking it. macOS says: “${s.upload_error}” Check in System Settings ▸ your name ▸ iCloud that you are signed in and that there is space left.</p>` : s.uploaded === false && html`<p class="muted">macOS is still uploading it to iCloud.</p>`}`}
    ${s.state === "empty" && html`<p>Nothing is recorded yet. The first thing you record is saved.</p>`}
    ${s.state === "off" && html`<p class="note warn">There is no backup. If this computer or its disk is lost, so is what you recorded.</p>`}
    ${s.state === "failed" && html`<p class="note warn">${s.error}</p>`}
    ${s.folder && html`<p class="muted">Kept in: ${placeName(s.folder)}</p>`}
    ${s.folder !== GOOGLE && html`<p class="muted">${s.google ? "Google Drive: you sign in in your browser. JobView can see only the files it puts there." : "Google Drive needs a Google client first. The README says how to make one; then choose its file here."}</p>`}
    ${(s.versions.length > 0 || found) && html`<div class="fields"><label>Restore <select name="version">${html`<option value="">The newest${s.at && `, ${when(s.at)}`}</option>`}${s.versions.map((v) => html`<option value="${v}" ${v === chosen && "selected"}>${versionName(v)}</option>`)}</select></label>
      <button type="button" data-backup-do="restore" class="${found && "primary"}">Restore</button>${found && html`<button type="button" data-backup-do="keep">${s.fresh ? "Start new" : "Keep what is here"}</button>`}</div>
      <p class="muted">What is on this computer now is put aside first, in the folder <code>backups</code> next to the database.</p>`}
    <div class="actions">${s.state === "failed" && html`<button type="button" data-backup-do="now">Try again</button>`}${s.state !== "off" && html`<button type="button" data-backup-do="off">Turn off</button>`}
      ${s.usual && s.folder !== s.usual && html`<button type="button" data-backup-do="usual">Use ${placeName(s.usual).split(" ▸ ")[0]}</button>`}${s.folder === GOOGLE ? html`${s.state === "failed" && html`<button type="button" data-backup-do="google">Sign in again…</button>`}<button type="button" data-backup-do="google_sign_out">Sign out of Google</button>` : html`<button type="button" data-backup-do="${s.google ? "google" : "google_client"}">${s.google ? "Use Google Drive…" : "Set up Google Drive…"}</button>`}<button type="button" data-backup-do="folder">Choose another folder…</button><button type="button" data-backup-do="close">Close</button></div></form>`.text;
}

backupBox.addEventListener("click", async (event) => {
  const button = (event.target as Element).closest<HTMLButtonElement>("[data-backup-do]");
  if (!button) return;
  const todo = button.dataset.backupDo!;
  if (todo === "close") return backupBox.close();
  let action: BackupAction;
  if (todo === "folder") {
    const path = await api.pickFolder("Choose where to keep the backup");
    if (!path) return;
    action = { do: "folder", path };
  } else if (todo === "google_client") {
    const path = await api.pickClient("Choose the file of the Google client");
    if (!path) return;
    action = { do: "google_client", path };
  } else if (todo === "restore") action = { do: "restore", version: backupBox.querySelector("select")?.value || null };
  else action = { do: todo as "now" | "keep" | "usual" | "off" | "google" | "google_sign_out" };
  saving = true;
  for (const b of backupBox.querySelectorAll("button")) b.disabled = b.dataset.backupDo !== "close";
  if (todo === "google") backupBox.querySelector(".actions")!.insertAdjacentHTML("beforebegin", html`<p class="note">Go on in your browser: sign in to Google and allow JobView its own files.</p>`.text);
  try {
    const missing = await api.backUp(action);
    take(await api.load());
    draw();
    if (todo === "restore") {
      backupBox.close();
      askAboutPlan();
      say(missing ? `Restored. Not in the backup: ${plural(missing, "model file")}.` : "Restored.", missing > 0);
    } else if (todo === "keep") backupBox.close();
  } catch (e) {
    backupBox.close();
    say(String(e), true);
  }
  saving = false;
  await lookAtBackup().catch((e) => say(String(e), true));
});

/** Reads how the repository stands. `ask`: asks its server too, for what others have done. */
async function lookAtRepo(ask: boolean): Promise<void> {
  if (looking) return;
  looking = ask;
  if (projectBox.open) drawProject();
  try {
    const now = await api.repo(ask);
    if (ask && now.state === "connected") looked = { at: Date.now(), error: now.error };
    const same = JSON.stringify([now.newer, now.commits, now.repo]) === JSON.stringify([repo?.newer, repo?.commits, repo?.repo]);
    repo = now;
    if (!same && page === "next") drawMain();
    else if (!same) drawStatus();
  } finally {
    if (ask) looking = false;
    if (projectBox.open) drawProject();
  }
}

/** Nobody waits for it, so what goes wrong is only in the dialog and the error log. */
const lookQuietly = (ask: boolean) => lookAtRepo(ask).catch((e) => api.log(`The repository can't be read. ${e}`));

const LOOK_EVERY = 15 * 60_000;
const isDue = () => !looked || Date.now() - looked.at > LOOK_EVERY - 1000;

async function openProject(): Promise<void> {
  await lookAtRepo(false);
  drawProject();
  if (!projectBox.open) projectBox.showModal();
}

function drawProject(): void {
  if (!repo) return;
  const { state: stand, folder, repo: name, branch, behind, newer, commits } = repo;
  const at = projectBox.querySelector(".scroll")?.scrollTop ?? 0;
  const says = {
    no_folder: html`<p>Choose the folder with the project's files. JobView then shows its parts in 3D, and what has changed in its repository.</p>`,
    no_git: html`<p class="note warn">JobView can't find git on this computer, so it can't tell what has changed in the project.</p>`,
    not_git: html`<p>The folder isn't a git repository, so JobView can't tell what has changed in it.</p>`,
    local: html`<p>The repository is only on this computer: it has no <code>origin</code>.</p>`,
    connected: "",
  }[stand];
  const since = newer === null ? html`<p class="note warn">The commit that the list was made from, ${state.commit}, isn't in this repository. Is it the right folder?</p>`
    : newer === 0 ? html`<p>Nothing has changed there since the list was made, at ${state.commit}.</p>`
    : html`<p>${plural(newer, "commit")} since the list was made, at ${state.commit}. The list doesn't change by itself, so check whether they change any parts or quantities.</p>
      <div class="scroll"><ul class="rows commits">${commits.map(commitRow)}</ul></div>${newer > commits.length && html`<p class="muted">The newest ${commits.length} of them.</p>`}`;
  projectBox.innerHTML = html`<form><h2 id="project-title">${state.name}</h2>
    ${folder && html`<p class="muted">Folder: ${folder}${name && html`<br />Repository: <button type="button" class="link" data-url="https://github.com/${name}">${name}</button>`}</p>`}
    ${says}${(stand === "connected" || stand === "local") && since}
    ${stand === "connected" && behind > 0 && html`<p>Your folder${branch && ` is on the branch ${branch} and`} doesn't have ${plural(behind, "commit")} of the main branch yet. JobView never changes your files or branches, so pull when it suits you.</p>`}
    ${looked?.error && html`<p class="note warn">The newest commits may be missing. ${looked.error}</p>`}
    ${stand === "connected" && html`<p class="muted" role="status">${looking ? "Asking the server…" : looked && `${looked.error ? "Last tried" : "Last checked"} at ${new Date(looked.at).toTimeString().slice(0, 5)}. JobView checks every 15 minutes.`}</p>`}
    <div class="actions">${stand === "connected" && html`<button type="button" data-project-do="look" ${looking && html`disabled`}>Check now</button>`}<button type="button" data-project-do="folder" class="${!folder && "primary"}">Choose ${folder ? "another" : "the"} folder…</button><button type="button" data-project-do="close" autofocus>Close</button></div></form>`.text;
  const scroll = projectBox.querySelector(".scroll");
  if (scroll) scroll.scrollTop = at;
}

projectBox.addEventListener("click", async (event) => {
  const todo = (event.target as Element).closest<HTMLElement>("[data-project-do]")?.dataset.projectDo;
  if (todo === "close") projectBox.close();
  else if (todo === "look") await lookQuietly(true);
  else if (todo === "folder") {
    // Closed first: what is said about a wrong folder would be behind it.
    projectBox.close();
    if (await chooseFolder()) await openProject();
  }
});

async function openClaude(): Promise<void> {
  const now = await api.claude();
  drawClaude(now);
  if (!claudeBox.open) claudeBox.showModal();
}

function drawClaude({ state, command, by_hand }: Claude, note: Html | string = "", bad = false): void {
  const says = {
    missing: html`<p class="note warn">JobView can't find Claude Code on this computer. If it is installed, run this in a terminal:</p><p><code>${by_hand}</code></p>`,
    unsettled: html`<p class="note warn">Move JobView to Applications and start it from there. Then you can add it here.</p>`,
    off: html`<p>JobView isn't in Claude Code yet.</p>`,
    on: html`<p>JobView is in Claude Code, for every project on this computer.</p>`,
    other: html`<p class="note warn">Claude Code uses another JobView: <code>${command}</code></p>`,
  }[state];
  claudeBox.innerHTML = html`<form><h2 id="claude-title">Claude Code</h2>
    <p class="muted">Claude Code can read what JobView shows, and record purchases and finished work or change the list when you ask it to. Your data stays in JobView, but what Claude Code reads goes to Anthropic, like the rest of your conversation with it.</p>
    ${says}${note && html`<p class="note ${bad && "warn"}" role="status">${note}</p>`}
    <div class="actions">${(state === "on" || state === "other") && html`<button type="button" data-claude-do="remove">Remove from Claude Code</button>`}<button type="button" data-claude-do="close">Close</button>${(state === "off" || state === "other") && html`<button type="button" class="primary" data-claude-do="add">${state === "off" ? "Add to Claude Code" : "Use this JobView"}</button>`}</div></form>`.text;
}

claudeBox.addEventListener("click", async (event) => {
  const todo = (event.target as Element).closest<HTMLElement>("[data-claude-do]")?.dataset.claudeDo;
  if (!todo) return;
  if (todo === "close") return claudeBox.close();
  for (const b of claudeBox.querySelectorAll("button")) b.disabled = b.dataset.claudeDo !== "close";
  let [note, bad] = [todo === "add" ? "Added. Claude Code has it from its next start." : "Removed. A Claude Code that is running keeps it until it ends.", false];
  try {
    await api.setClaude(todo === "add");
  } catch (e) {
    [note, bad] = [String(e), true];
  }
  try {
    drawClaude(await api.claude(), note, bad);
  } catch (e) {
    claudeBox.close();
    say(String(e), true);
  }
});

function drawDetail(): void {
  const it = selected ? items.get(selected) : undefined;
  if (!it) selected = null;
  detail.hidden = !it && !docked();
  fill(detail, it ? drawn(it.name, () => itemDetail(it)) : nothing);
  try {
    place(detail);
  } catch (e) {
    api.log(`The model of ${selected} can't be shown. ${e}`);
  }
  for (const split of document.querySelectorAll<HTMLElement>("[data-split]")) split.hidden = $(split.dataset.split!).hidden;
}

// ------------------------------------------------------------------ the history, a newer plan, and what is wrong

const HOW: Record<Differs["how"], string> = { added: "New", changed: "Changed", removed: "Gone" };
const BY: Record<Entry["by"], string> = { app: "JobView", mcp: "Claude Code", update: "New plan", restore: "Went back" };

const differences = (of: Differs[]) => html`<table class="differs"><tbody>${of.map((d) => html`<tr><td class="how">${HOW[d.how]}</td><td>${d.name}${d.detail && html`<br /><span class="muted">${d.detail}</span>`}${d.kept && html` <span class="badge started">stays as you have it</span>`}</td></tr>`)}</tbody></table>`;

let entries: Entry[] = [];
/** Asked once whether to go back to before this entry. */
let goingBack: number | null = null;

async function openHistory(): Promise<void> {
  entries = await api.history();
  goingBack = null;
  drawHistory();
  if (!historyBox.open) historyBox.showModal();
}

function drawHistory(): void {
  const at = historyBox.querySelector(".scroll")?.scrollTop ?? 0;
  const wide = new Set([...historyBox.querySelectorAll<HTMLDetailsElement>("details[open]")].map((d) => d.dataset.entry));
  historyBox.innerHTML = html`<form><h2 id="history-title">History</h2>
    <p class="muted">What changed, the newest first. Going back changes only the parts list and the works orders. Purchases, prices, progress and notes stay, and the database is copied to <code>backups</code> first.</p>
    ${entries.length ? html`<div class="scroll"><ul class="history">${entries.map((e) => html`<li><div class="grow"><p>${e.what}</p><p class="muted">${when(e.at)} · ${BY[e.by]}</p>
      ${e.differs.length > 0 && html`<details data-entry="${e.id}" ${wide.has(String(e.id)) && html`open`}><summary>${plural(e.differs.length, "row")} of the list</summary>${differences(e.differs)}</details>`}</div>
      ${e.differs.length > 0 && html`<button type="button" class="small ${goingBack === e.id && "primary"}" data-go-back="${e.id}">${goingBack === e.id ? "Really undo this and all later ones?" : "Go back to before this"}</button>`}</li>`)}</ul></div>` : html`<p>Nothing has changed since JobView began to keep a history.</p>`}
    <div class="actions"><button type="button" data-dialog-close>Close</button></div></form>`.text;
  const scroll = historyBox.querySelector(".scroll");
  if (scroll) scroll.scrollTop = at;
}

function openProblems(): void {
  const link = (key: string | null, of: ReadonlyMap<string, { name: string }>, what: "item" | "order") => key !== null && of.has(key) && html`<button type="button" class="small" data-show-${new Html(what)}="${key}">Show</button>`;
  problemsBox.innerHTML = html`<form><h2 id="problems-title">${plural(state.problems.length, "problem")} with the list</h2>
    <p class="muted">Everything else works. Figures that these touch may be wrong.</p>
    <div class="scroll"><ul class="history">${state.problems.map((p) => html`<li><div class="grow"><p>${prose(p.text)}</p><p class="muted">${p.todo}</p></div>${link(p.order, orders, "order") || link(p.item, items, "item")}</li>`)}</ul></div>
    <div class="actions"><button type="button" data-history>History…</button><button type="button" data-dialog-close>Close</button></div></form>`.text;
  if (!problemsBox.open) problemsBox.showModal();
}

function openPlan(): void {
  const { offer } = state;
  if (!offer) return;
  const kept = offer.differs.filter((d) => d.kept).length;
  planBox.innerHTML = html`<form><h2 id="plan-title">Take on the newer plan?</h2>
    <p>This JobView comes with plan ${offer.commit}. Your list started from plan ${state.commit}. This is what differs:</p>
    <div class="scroll">${differences(offer.differs)}</div>
    <p>${kept > 0 && html`<b>${kept} of these ${kept === 1 ? "stays" : "stay"} as you have ${kept === 1 ? "it" : "them"}</b>, because you changed ${kept === 1 ? "it" : "them"} or something of yours needs ${kept === 1 ? "it" : "them"}. `}Everything else you changed stays too, and so do your purchases, prices, progress and notes.</p>
    <p class="muted">The database is copied to <code>backups</code> first, and you can undo this in History.</p>
    <p class="note warn" role="alert" hidden></p>
    <div class="actions"><button type="button" data-dialog-close>Decide later</button><button type="button" data-plan-do="keep">Keep my list</button><button type="button" class="primary" data-plan-do="take">Take it on</button></div></form>`.text;
  if (!planBox.open) planBox.showModal();
}

/** Once after a start or a restored backup. Until there is an answer, What's next says so too. */
function askAboutPlan(): void {
  if (state.offer && !state.offer.refused && !document.querySelector("dialog[open]")) openPlan();
}

for (const box of [historyBox, problemsBox, planBox]) {
  box.addEventListener("click", (event) => {
    if ((event.target as Element).closest("[data-dialog-close]")) box.close();
  });
  box.addEventListener("close", () => void refresh());
}

historyBox.addEventListener("click", async (event) => {
  const id = Number((event.target as Element).closest<HTMLElement>("[data-go-back]")?.dataset.goBack);
  if (!id) return;
  if (goingBack !== id) {
    goingBack = id;
    return drawHistory();
  }
  historyBox.close();
  if (await apply({ do: "restore", before: id })) say("The list is as it was before that. This too is in the history.");
});

problemsBox.addEventListener("click", (event) => {
  const d = (event.target as Element).closest<HTMLElement>("[data-show-item], [data-show-order]")?.dataset;
  if (!d) return;
  problemsBox.close();
  if (d.showOrder) goTo(d.showOrder);
  else if (itemOf(d.showItem!).made) go({ page: "bom", selected: d.showItem! });
  else {
    filter.buying = "all";
    go({ page: "buying", selected: d.showItem! });
  }
});

planBox.addEventListener("click", async (event) => {
  const todo = (event.target as Element).closest<HTMLElement>("[data-plan-do]")?.dataset.planDo;
  if (!todo) return;
  planBox.close();
  if (await apply({ do: "plan", take: todo === "take" })) say(todo === "take" ? "Your list has the newer plan now." : "Your list stays as it is.");
});

/** The 3D view of the page and that of the side panel. Drawing the page again keeps them, turned as they were. */
const views = new Map<HTMLElement, { viewer: Viewer; shows: string }>();

function place(where: HTMLElement): void {
  const slot = where.querySelector<HTMLElement>("[data-view]");
  if (!slot) return;
  const [item, n] = [slot.dataset.view!, Number(slot.dataset.n)];
  const m = itemOf(item).models[n]!;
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
  // Not for each part that the arrow keys pass by.
  const loading = new Promise((r) => setTimeout(r, 120)).then(() => (view.shows === shows ? api.model(item, n, m) : Promise.reject("")));
  after(loading);
  loading.then(
    (model) => {
      if (view.shows !== shows) return; // another one was chosen meanwhile
      viewer.show(model, m.parts, "ghost");
      tell("");
    },
    (e) => {
      if (view.shows !== shows) return;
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

function select(key: string | null, where: string | null = null): void {
  [selected, spot, removing] = [key, where, null];
  drawMain();
  drawDetail();
  detail.scrollTop = 0;
}

/** Shows another page or order. Back returns to this one. */
function go(to: { page?: string; openOrder?: string | null; selected?: string | null }, remember = true): void {
  if (remember) past.push({ page, openOrder, selected });
  if (to.page && to.page !== page) search = "";
  page = to.page ?? page;
  openOrder = to.openOrder === undefined ? openOrder : to.openOrder;
  [selected, spot, removing] = [to.selected ?? null, null, null];
  draw();
  if (remember) [main, ...main.querySelectorAll(".col")].forEach((e) => (e.scrollTop = 0));
  document.querySelector("#list .on, #main tr.on")?.scrollIntoView({ block: "nearest" });
}

const goTo = (order: string, remember = true) => go({ page: "orders", openOrder: order }, remember);

function back(): void {
  const to = past.pop();
  if (to) go(to, false);
}

async function chooseFolder(): Promise<boolean> {
  const path = await api.pickFolder(`Where are the files of ${state.name}?`);
  if (!path || !(await apply({ do: "folder", path }))) return false;
  looked = undefined;
  void lookQuietly(false).then(() => lookQuietly(true));
  return true;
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
  const at = target.closest<HTMLElement>("button, [data-order], [data-item]");
  if (!at) return;
  const d = at.dataset;
  if (d.page) {
    if (d.page !== page) go({ page: d.page });
  } else if (d.stage) {
    filter.orders = "all";
    const first = [...orders.values()].find((o) => o.stage === d.stage);
    if (first) goTo(first.key);
    $(`stage-${state.stages.indexOf(d.stage)}`).scrollIntoView();
  } else if (d.filter) {
    if (page === "next") go({ page: "buying" });
    filter[page] = d.filter;
    draw();
    list.scrollTop = main.scrollTop = 0;
    tools.querySelector<HTMLElement>(`[data-filter="${d.filter}"]`)?.focus();
  } else if (d.by) {
    byShop = d.by === "shop";
    draw();
    tools.querySelector<HTMLElement>(`[data-by="${d.by}"]`)?.focus();
  } else if (d.open) {
    const set = search ? shut : open;
    if (!set.delete(d.open)) set.add(d.open);
    drawMain();
  } else if (d.url) {
    api.openLink(d.url);
  } else if ("export" in d) {
    await exportList();
  } else if ("back" in d) {
    back();
  } else if ("close" in d) {
    select(null);
  } else if (d.do) {
    await apply({ do: d.do as "start" | "finish" | "reopen", order: openOrder! });
  } else if (d.source) {
    editing = { item: selected!, source: d.source === "new" ? "new" : Number(d.source) };
    drawDetail();
    detail.querySelector<HTMLInputElement>('#source [name="shop"]')?.focus();
  } else if (d.prefer) {
    editing = null;
    await apply({ do: "prefer_source", item: selected!, id: Number(d.prefer) });
  } else if (d.removeSource) {
    editing = null;
    if (await apply({ do: "remove_source", item: selected!, id: Number(d.removeSource) })) say("Source removed.");
  } else if ("searched" in d) {
    searching = d.searched || null;
    drawDetail();
    detail.querySelector<HTMLInputElement>('#searched [name="note"]')?.focus();
  } else if ("searchAgain" in d) {
    await apply({ do: "searched", item: selected!, note: null });
  } else if (d.arrive) {
    await apply({ do: "arrive", ids: d.arrive.split(" ").map(Number), date: today() });
  } else if (d.unbuy) {
    await apply({ do: "unbuy", id: Number(d.unbuy) });
  } else if (d.tickOrder) {
    basket.clear();
    for (const { i } of lacks(orderOf(d.tickOrder)).now) basket.add(i.key);
    filter.buying = "ticked";
    go({ page: "buying" });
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
      const { price } = itemOf(l.item);
      if (price !== null && !l.paid.value) l.paid.value = (price * Number(l.packs.value)).toFixed(2);
    }
    sumRecord();
  } else if ("updates" in d) {
    await checkForUpdates();
  } else if ("claude" in d) {
    await openClaude();
  } else if ("history" in d) {
    problemsBox.close();
    await openHistory().catch((e) => say(String(e), true));
  } else if ("problems" in d) {
    openProblems();
  } else if ("plan" in d) {
    openPlan();
  } else if ("log" in d) {
    await openLog();
  } else if ("reload" in d) {
    await start();
  } else if ("backup" in d) {
    await openBackup();
  } else if ("project" in d) {
    await openProject().catch((e) => say(String(e), true));
  } else if ("folder" in d) {
    await chooseFolder();
  } else if (d.model) {
    [removing] = [null, chosen.set(d.model, Number(d.n))];
    drawMain();
    drawDetail();
  } else if (d.stepview) {
    await openInStepView(d.stepview, Number(d.n));
  } else if ("fit" in d) {
    views.get(at.closest<HTMLElement>("#main, #detail")!)?.viewer.fit();
  } else if (d.editPart !== undefined) {
    edit.openPart(d.editPart || null);
  } else if (d.retire) {
    edit.openRetire(d.retire);
  } else if (d.editOrder !== undefined) {
    edit.openOrder(d.editOrder || null);
  } else if (d.editParts) {
    edit.openParts(d.editParts);
  } else if (d.removeOrder) {
    edit.openRemoveOrder(d.removeOrder);
  } else if ("waiting" in d) {
    await edit.openWaiting();
  } else if (d.replaceModel) {
    const { id, name } = items.get(d.replaceModel)!.models[Number(d.n)]!;
    const path = await api.pickModel(`Another model in place of ${name}`);
    if (path && await apply({ do: "edit", edits: [{ do: "replace_model", part: d.replaceModel, model: id ?? name, path }] })) {
      chosen.delete(d.replaceModel);
      draw();
      say("Replaced. JobView keeps its own copy.");
    }
  } else if (d.addModel) {
    await chooseModel(d.addModel);
  } else if (d.removeModel) {
    const { id, name } = items.get(d.removeModel)!.models[Number(d.n)]!;
    const which = `${d.removeModel}\n${id ?? name}`;
    if (removing === which) {
      chosen.delete(d.removeModel);
      removing = null;
      await apply({ do: "edit", edits: [{ do: "remove_model", part: d.removeModel, model: id ?? name }] });
    } else {
      removing = which;
      drawMain();
      drawDetail();
    }
  } else {
    const row = at.closest<HTMLElement>("[data-order], [data-item]");
    if (row?.dataset.order && row.dataset.order !== openOrder) goTo(row.dataset.order);
    else if (row?.dataset.order) go({ page: "orders" }, page !== "orders");
    else if (row?.dataset.item) select(row.dataset.item, row.dataset.spot);
  }
});

document.addEventListener("toggle", (event) => {
  const at = event.target as HTMLDetailsElement;
  const key = at.dataset?.details;
  if (key) opened[at.open ? "add" : "delete"](key);
}, true);

// A model file dropped on the window goes to the part that is showing.
api.onDrop(async (paths) => {
  const item = current();
  if (!item) return say("Choose a part first, then drop its model file.", true);
  for (const path of paths) await addModel(item, path);
});

document.addEventListener("input", (event) => {
  const at = event.target as HTMLInputElement;
  if (record.contains(at)) return sumRecord();
  if (at.closest("dialog")) return;
  if (at.id !== "search") return;
  search = at.value;
  shut.clear();
  drawList();
  drawMain();
});

document.addEventListener("change", async (event) => {
  const at = event.target as HTMLInputElement;
  if (at.id === "note") {
    // Not drawn again: that could swallow the click that took the user out of the box.
    await apply({ do: "note", order: openOrder!, text: at.value }, false);
  } else if (at.dataset.price) {
    const price = readMoney(at.value);
    const i = itemOf(at.dataset.price);
    if (Number.isNaN(price)) return say("Write the amount like 12.50.", true);
    // Not drawn again: the row would go, and with it the place of someone filling in several.
    if (price === null && !i.sources.length) return;
    if (await apply({ do: "price", item: i.key, price, supplier: i.supplier, url: i.url }, false)) say(price === null ? "Price removed." : `${i.name}: ${money(price)}.`);
  } else if (at.dataset.tick || at.dataset.tickAll) {
    for (const k of (at.dataset.tick ?? at.dataset.tickAll!).split("\n")) basket[at.checked ? "add" : "delete"](k);
    if (!basket.size && filter.buying === "ticked") filter.buying = "buy";
    drawTools();
    drawMain();
    main.querySelector<HTMLElement>(at.dataset.tick ? `[data-tick="${CSS.escape(at.dataset.tick)}"]` : `[data-tick-all="${CSS.escape(at.dataset.tickAll!)}"]`)?.focus();
  } else if (at.dataset.step) {
    const o = orderOf(openOrder!);
    await apply({ do: "step", order: o.key, step: o.steps[Number(at.dataset.step)]!, done: at.checked });
  }
});

document.addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target as HTMLFormElement;
  if (form.id === "record-form") return saveRecord(form);
  const text = (name: string) => String(new FormData(form).get(name) ?? "").trim();
  const item = selected!;
  if (form.id === "source") {
    const currency = text("currency");
    const price = readMoney(text("price"), currency);
    if (Number.isNaN(price)) return say("Write the amount like 12.50.", true);
    const id = form.dataset.id ? Number(form.dataset.id) : null;
    const was = items.get(item)!.sources.map((s) => s.id);
    if (!(await apply({ do: "source", item, id, quote: { shop: text("shop"), url: text("url"), price, currency } }, false))) return;
    // The one just saved stays in the form. A new one has a new id, and so has the parts list's own once it is changed.
    const now = items.get(item)!.sources;
    const saved = now.find((s) => s.id === id) ?? (id === null ? now.findLast((s) => !was.includes(s.id)) : now[0]);
    editing = saved ? { item, source: saved.id } : null;
    draw();
    say(id === null ? "Source added." : "Source saved.");
  } else if (form.id === "searched") {
    searching = null;
    if (await apply({ do: "searched", item, note: text("note") })) say("Noted, with today's date.");
  } else if (form.id === "buy") {
    const pounds = readMoney(text("paid"));
    if (Number.isNaN(pounds)) return say("Write the amount like 12.50.", true);
    const arrived = text("arrived") === "on";
    if (await apply({ do: "buy", lines: [{ item, packs: Number(text("packs")), paid: pounds, supplier: itemOf(item).supplier }], date: text("date"), arrived })) say("Purchase recorded.");
  }
});

/** The part that commands are about. */
const current = () => selected ?? (page === "orders" && openOrder ? orders.get(openOrder)?.item : null) ?? null;

async function exportList(): Promise<void> {
  if (page === "next") return say("Open the list that you want to save.");
  try {
    if (await api.exportList(page, `cj4-${page}-${today()}.csv`)) say("Saved.");
  } catch (e) {
    say(String(e), true);
  }
}

async function openInStepView(item: string, n: number): Promise<void> {
  say("");
  await api.showInStepView(item, n).catch((e) => say(String(e), true));
}

const chooseModel = async (item: string) => addModel(item, await api.pickModel(`A model of ${itemOf(item).name}`));

const openLog = () => api.showLog().catch((e) => say(String(e)));

/** The commands of the menu bar: src-tauri/src/menu.rs. */
async function command(id: string): Promise<void> {
  if (id === "log") return openLog();
  if (document.querySelector("dialog[open]") || !state) return;
  const item = current();
  if (PAGES.some(([k]) => k === id)) {
    if (id !== page) go({ page: id });
  } else if (id.startsWith("theme-")) setTheme(id.slice(6));
  else if (id === "back") back();
  else if (id === "find") {
    if (page === "next") go({ page: "orders" });
    searchBox.select();
  } else if (id === "project") await openProject().catch((e) => say(String(e), true));
  else if (id === "export") await exportList();
  else if (id === "record") openRecord();
  else if (id === "history") await openHistory().catch((e) => say(String(e), true));
  else if (id === "add-part") edit.openPart(null);
  else if (id === "add-order") edit.openOrder(null);
  else if (id === "changes") edit.waits() ? await edit.openWaiting() : say("No changes are put aside. “Add to a set…” in a change to the list does that.");
  else if (id === "change-order" || id === "order-parts") {
    if (page !== "orders" || !openOrder) say("Open a works order first.");
    else if (id === "change-order") edit.openOrder(openOrder);
    else edit.openParts(openOrder);
  }
  else if (id === "backup") await openBackup();
  else if (id === "claude") await openClaude();
  else if (id === "updates") await checkForUpdates();
  else if (!item) say("Choose a part first.");
  else if (id === "change-part") edit.openPart(item);
  else if (id === "retire-part") edit.openRetire(item);
  else if (id === "add-model") await chooseModel(item);
  else if (id === "stepview") {
    const shown = document.querySelector<HTMLElement>(`[data-stepview="${CSS.escape(item)}"]`);
    if (shown) await openInStepView(item, Number(shown.dataset.n));
    else say("That part has no model file.");
  }
}
api.onMenu(command);

/** The keys of those commands where there is no menu bar. */
const KEYS: Record<string, string> = { "1": "next", "2": "orders", "3": "buying", "4": "bom", "[": "back", f: "find", o: "add-model", O: "stepview", b: "record", E: "export", e: "change-part", n: "add-part", N: "add-order" };

document.addEventListener("keydown", (event) => {
  if (document.querySelector("dialog[open]") || !state) return;
  if ((event.metaKey || event.ctrlKey) && !api.hasMenu()) {
    const id = KEYS[event.shiftKey ? event.key.toUpperCase() : event.key];
    if (!id) return;
    event.preventDefault();
    return void command(id);
  }
  const target = event.target as HTMLElement;
  if (event.key === "Escape") {
    if (target === searchBox && search) {
      search = searchBox.value = "";
      return draw();
    }
    if (target.matches("input, textarea")) return target.blur();
    return selected ? select(null) : undefined;
  }
  // From the search box, down goes to what it found.
  if (target === searchBox && event.key === "ArrowDown") (page === "orders" ? list : main).focus();
  else if (target.matches("input:not([type=checkbox]), textarea, button, summary")) return;
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (moveTo(event.key)) event.preventDefault();
});

/** Moves through the list by keyboard. False if the key does nothing. */
function moveTo(key: string): boolean {
  if (page === "next") return false;
  const pane = page === "orders" ? list : main;
  const rows = [...pane.querySelectorAll<HTMLElement>("li[data-order], tr[data-item]")];
  const at = rows.findIndex((r) => r.classList.contains("on"));
  const row = rows[at];
  if (page === "buying" && key === " " && row) {
    row.querySelector<HTMLInputElement>("[data-tick]")!.click();
    main.focus();
    return true;
  }
  if (page === "bom" && row && (key === "ArrowRight" || key === "ArrowLeft")) {
    const twist = row.querySelector<HTMLElement>("[data-open]");
    if (twist && (twist.ariaExpanded === "true") === (key === "ArrowLeft")) twist.click();
    return true;
  }
  const last = rows.length - 1;
  const to = { ArrowDown: Math.min(at + 1, last), ArrowUp: Math.max(at - 1, 0), Home: 0, End: last }[key];
  if (to === undefined || last < 0) return false;
  const { order, item, spot } = rows[to]!.dataset;
  if (order) goTo(order, false);
  else select(item!, spot);
  pane.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  return true;
}

// Something else recorded a change. Not while the user is writing: drawing again would lose the text.
let stale = false;
async function refresh(): Promise<void> {
  if (!stale || record.open || historyBox.open || planBox.open || edit.isOpen() || saving || document.activeElement?.closest("form, textarea, [data-price]")) return;
  stale = false;
  try {
    take(await api.load());
    draw();
    await lookAtBackup();
    await lookQuietly(false);
  } catch (e) {
    say(String(e), true);
  }
}
api.onChange(() => {
  stale = true;
  void refresh();
});
document.addEventListener("focusout", () => setTimeout(refresh, 300));
record.addEventListener("close", () => void refresh());

// An app has no page to reload or go back from.
document.addEventListener("contextmenu", (event) => {
  if (!(event.target as Element).matches("input, textarea")) event.preventDefault();
});

// The widths of the panes, kept.
for (const split of document.querySelectorAll<HTMLElement>("[data-split]")) {
  const pane = $(split.dataset.split!);
  const key = `width:${pane.id}`;
  const set = (width: number) => (pane.style.flexBasis = `${Math.round(Math.min(Math.max(width, 220), 560))}px`);
  const kept = Number(localStorage.getItem(key));
  if (kept) set(kept);
  split.addEventListener("pointerdown", (down) => {
    const [from, way] = [pane.offsetWidth, pane === detail ? -1 : 1];
    split.setPointerCapture(down.pointerId);
    split.onpointermove = (e) => set(from + (e.clientX - down.clientX) * way);
    split.onlostpointercapture = () => {
      split.onpointermove = null;
      localStorage.setItem(key, String(pane.offsetWidth));
    };
  });
}

edit.start({
  state: () => state,
  take: (s, says) => {
    take(s);
    draw();
    say(says);
  },
  changed: () => {
    drawStatus();
    void refresh();
  },
});

const checkForUpdates = offerUpdates("JobView", searchBox);
let setTheme = (_: string): void => {};
/** Gets the list and draws all of it. If there is no list to be had, the window says why. */
async function start(): Promise<void> {
  try {
    take(await api.load());
  } catch (e) {
    fill(main, drawn("The parts list", () => { throw e; }));
    return;
  }
  open.add(`/${state.root}`);
  draw();
  if (started) return;
  started = true;
  void lookAtBackup().catch((e) => say(String(e), true)).then(askAboutPlan);
  // First what is known already, then what the server says.
  void lookQuietly(false).then(() => lookQuietly(true));
  setInterval(() => void lookQuietly(true), LOOK_EVERY);
  // The user may have pulled in the meantime, or the computer slept.
  window.addEventListener("focus", () => void lookQuietly(isDue()));
  // The edges and the parts without a colour of their own go by the theme.
  setTheme = themeButton($<HTMLButtonElement>("theme"), () => {
    views.forEach((v) => (v.shows = ""));
    [main, detail].forEach(place);
  });
}
let started = false;

// What nothing else caught.
window.addEventListener("error", (e) => e.error && unexpected(e.error));
window.addEventListener("unhandledrejection", (e) => unexpected(e.reason));
function unexpected(e: unknown): void {
  api.log(e instanceof Error ? (e.stack ?? e.message) : String(e));
  say(`Something went wrong: ${e instanceof Error ? e.message : e} The error log has more.`, true);
}

await start();

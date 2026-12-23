import * as api from "./api.ts";
import { Html, amount, day, html, money, orderNumber, plural, readMoney, today } from "./format.ts";
import type { Change, Item, Order, State, Status, Wait } from "./types.ts";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const [nav, main, detail, message] = [$("nav"), $("main"), $("detail"), $("message")];

let state!: State;
let items = new Map<string, Item>();
let orders = new Map<string, Order>();
let page = "next";
let selected: { kind: "order" | "item"; key: string } | null = null;
let search = "";
const filter: Record<string, string> = { orders: "all", buying: "buy" };
const open = new Set<string>();
/** Closed by hand during a search, which opens everything it finds. */
const shut = new Set<string>();

const PAGES: [string, string][] = [["next", "What's next"], ["orders", "Works orders"], ["buying", "Buying"], ["bom", "Bill of materials"]];
const STATUS: Record<Status, string> = { waiting: "Waiting", ready: "Ready", started: "Started", done: "Done" };

// ------------------------------------------------------------------ pieces

const badge = (s: Status) => html`<span class="badge ${s}">${STATUS[s]}</span>`;
const orderLink = (o: Order) => html`<button class="link" data-order="${o.key}"><span class="number">${orderNumber(o.number)}</span> ${o.name}</button>`;
const itemLink = (i: Item) => html`<button class="link" data-item="${i.key}">${i.name}</button>`;
const issueLink = (n: number | null) => n !== null && state.tracker && html`<button class="link" data-url="${state.tracker}${n}">Issue #${n}</button>`;
/** Text with `code` in it. */
const prose = (text: string) => text.split("`").map((t, n) => (n % 2 ? html`<code>${t}</code>` : html`${t}`));
const makers = (key: string) => [...orders.values()].filter((o) => o.item === key);
const coming = (i: Item) => (i.made ? 0 : i.bought - i.arrived);

function costText(i: Item, times = 1): Html {
  const { known, unpriced } = i.cost;
  if (!known && unpriced) return html`<span class="quiet">no price</span>`;
  return html`${money(known * times)}${unpriced > 0 && html` <span class="quiet">+ ${unpriced} without a price</span>`}`;
}

function waitsShort(o: Order): string {
  const by = (kind: Wait["kind"]) => o.waits.filter((w) => w.kind === kind);
  const after = by("order").map((w) => orderNumber(orders.get((w as { order: string }).order)!.number));
  const parts = by("part").length;
  return [by("hold").length && "a design", after.length > 3 ? plural(after.length, "order") : after.join(", "), parts && plural(parts, "part")].filter(Boolean).join(" and ");
}

// ------------------------------------------------------------------ pages

function next(): Html {
  const all = [...orders.values()].filter((o) => !o.dropped);
  const started = all.filter((o) => o.status === "started");
  const ready = all.filter((o) => o.status === "ready");
  // Orders that nothing but shopping holds up, with nothing on the list that has to wait.
  const wanted = all.flatMap((o) => {
    if (o.status !== "waiting") return [];
    const parts = o.waits.flatMap((w) => (w.kind === "part" ? [{ i: items.get(w.item)!, short: w.short - w.coming }] : []));
    if (parts.length < o.waits.length || parts.some(({ i }) => i.made || !i.released)) return [];
    const buy = parts.filter((p) => p.short > 0);
    const cost = buy.reduce((t, { i, short }) => t + (i.price ?? 0) * Math.ceil(short / i.pack), 0);
    return buy.length ? [{ o, buy, cost, unpriced: buy.filter(({ i }) => i.price === null).length }] : [];
  });
  const on_way = state.purchases.filter((p) => !p.arrived_on);
  const holds = all.filter((o) => o.hold && o.status === "waiting");
  const { spent, to_spend, unpriced, paid_unknown } = state.money;
  const done = all.filter((o) => o.status === "done").length;
  return html`
    <header><h1>${state.name}</h1></header>
    <dl class="totals">
      <div><dt>Works orders done</dt><dd>${done} of ${all.length}</dd></div>
      <div><dt>Spent</dt><dd>${money(spent)}</dd>${paid_unknown > 0 && html`<p>${plural(paid_unknown, "purchase")} without an amount</p>`}</div>
      <div><dt>Still to buy</dt><dd>${money(to_spend)}</dd>${unpriced > 0 && html`<p>plus <button class="link" data-filter="unpriced">${plural(unpriced, "part")} without a price</button></p>`}</div>
    </dl>
    ${started.length > 0 && html`<section><h2>In progress</h2><ul class="rows">${started.map((o) => html`<li>${orderLink(o)}<span class="quiet">${o.ticked.filter(Boolean).length} of ${plural(o.steps.length, "step")}</span></li>`)}</ul></section>`}
    <section><h2>Ready to start</h2>
      ${ready.length ? html`<ul class="rows">${ready.map((o) => html`<li>${orderLink(o)}<span class="quiet">${o.stage}</span></li>`)}</ul>` : html`<p class="quiet">Nothing. Everything left waits for parts or other orders.</p>`}
    </section>
    <section><h2>Buy next</h2>
      ${wanted.length ? html`<p class="quiet">These orders wait for nothing but parts you can order now.</p><ul class="rows">${wanted.map(({ o, buy, cost, unpriced }) => html`<li>${orderLink(o)}<span class="quiet">${plural(buy.length, "part")}${cost > 0 && `, ${money(cost)}`}${unpriced > 0 && `, ${unpriced} without a price`}</span></li>`)}</ul>` : html`<p class="quiet">Nothing right now.</p>`}
    </section>
    ${on_way.length > 0 && html`<section><h2>On its way</h2><ul class="rows">${on_way.map((p) => html`<li>${itemLink(items.get(p.item)!)}<span class="quiet">bought ${day(p.ordered_on)}</span></li>`)}</ul></section>`}
    ${holds.length > 0 && html`<section><h2>Not designed yet</h2><ul class="rows">${holds.map((o) => html`<li>${orderLink(o)}<span class="quiet">${o.hold}</span></li>`)}</ul></section>`}
    <section><h2>Progress</h2><table><thead><tr><th>Stage</th><th class="n">Done</th><th class="n">Started</th><th class="n">Ready</th><th class="n">Waiting</th></tr></thead><tbody>
      ${state.stages.map((s) => {
        const of = all.filter((o) => o.stage === s);
        const n = (x: Status) => of.filter((o) => o.status === x).length || html`<span class="quiet">–</span>`;
        return html`<tr><td>${s}</td><td class="n">${n("done")}</td><td class="n">${n("started")}</td><td class="n">${n("ready")}</td><td class="n">${n("waiting")}</td></tr>`;
      })}
    </tbody></table></section>
    <p class="quiet foot">Quantities read from the CJ4 repository at ${state.commit}.</p>`;
}

const found = (...text: string[]) => text.join(" ").toLowerCase().includes(search.trim().toLowerCase());

function tools(choices: [string, string][], what: string): Html {
  return html`<div class="tools">
    <input type="search" id="search" placeholder="Search" aria-label="Search" value="${search}" />
    ${choices.length > 0 && html`<div class="choices" role="group" aria-label="Show">${choices.map(([k, name]) => html`<button data-filter="${k}" aria-pressed="${String(filter[page] === k)}">${name}</button>`)}</div>`}
    <button data-export="${what}">Save as spreadsheet…</button>
  </div>`;
}

function ordersPage(): Html {
  const shown = [...orders.values()].filter((o) => (filter.orders === "all" || o.status === filter.orders) && found(orderNumber(o.number), o.name, o.stage));
  return html`<header><h1>Works orders</h1></header>
    ${tools([["all", "All"], ["ready", "Ready"], ["started", "Started"], ["waiting", "Waiting"], ["done", "Done"]], "orders")}
    ${!shown.length && html`<p class="quiet">None.</p>`}
    ${state.stages.map((s) => {
      const of = shown.filter((o) => o.stage === s);
      return of.length > 0 && html`<section><h2>${s}</h2><table class="pick"><thead><tr><th class="wo">Number</th><th>Works order</th><th class="st">Status</th><th class="wait">Waits for</th></tr></thead><tbody>
        ${of.map((o) => html`<tr data-order="${o.key}" class="${selected?.key === o.key && "on"}"><td class="number">${orderNumber(o.number)}</td><td><button class="link">${o.name}</button>${o.dropped && html` <span class="quiet">no longer in the plan</span>`}</td><td>${badge(o.status)}</td><td class="quiet">${waitsShort(o)}</td></tr>`)}
      </tbody></table></section>`;
    })}`;
}

function buyingPage(): Html {
  const pick: Record<string, (i: Item) => boolean> = {
    buy: (i) => i.packs_to_buy > 0,
    way: (i) => coming(i) > 0,
    here: (i) => i.arrived > 0,
    unpriced: (i) => i.packs_to_buy > 0 && i.price === null,
    all: () => true,
  };
  const shown = state.items.filter((i) => !i.made && pick[filter.buying!]!(i) && found(i.name, i.mpn, i.supplier, i.category));
  const total = (of: Item[]) => {
    const sum = of.reduce((t, i) => t + (i.price ?? 0) * i.packs_to_buy, 0);
    const none = of.filter((i) => i.packs_to_buy > 0 && i.price === null).length;
    return none && !sum ? plural(none, "part") + " without a price" : money(sum) + (none ? ` + ${none} without a price` : "");
  };
  return html`<header><h1>Buying</h1></header>
    ${tools([["buy", "To buy"], ["way", "On its way"], ["here", "Here"], ["unpriced", "No price"], ["all", "All"]], "buying")}
    ${shown.length ? html`<p class="sum">${plural(shown.length, "part")}. Still to buy: ${total(shown)}.</p>` : html`<p class="quiet">None.</p>`}
    ${[...new Set(shown.map((i) => i.category))].map((c) => {
      const of = shown.filter((i) => i.category === c);
      return html`<section><h2>${c} <span class="quiet">${total(of)}</span></h2><table class="pick"><thead><tr><th>Part</th><th class="n q">Needed</th><th class="n q">Here</th><th class="n q">To buy</th><th class="n p">Price</th><th class="n p">Cost</th></tr></thead><tbody>
        ${of.map((i) => html`<tr data-item="${i.key}" class="${selected?.key === i.key && "on"}"><td><button class="link">${i.name}</button>${!i.released && i.packs_to_buy > 0 && html`<br /><span class="quiet">Wait for ${orderNumber(orders.get(i.gate!)!.number)}</span>`}${i.dropped && html`<br /><span class="quiet">no longer in the plan</span>`}</td>
          <td class="n">${amount(i.needed, i.unit)}</td><td class="n">${i.arrived ? amount(i.arrived, i.unit) : html`<span class="quiet">–</span>`}</td>
          <td class="n">${i.packs_to_buy ? packs(i, i.packs_to_buy) : html`<span class="quiet">–</span>`}</td>
          <td class="n">${i.price === null ? html`<span class="quiet">none</span>` : money(i.price)}</td><td class="n">${i.price !== null && i.packs_to_buy > 0 && money(i.price * i.packs_to_buy)}</td></tr>`)}
      </tbody></table></section>`;
    })}`;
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
      html`<tr data-item="${key}" class="${selected?.key === key && "on"}"><td style="padding-left:${level * 20 + 4}px">${inside.length ? html`<button class="twist" data-open="${here}" aria-expanded="${String(wide)}" aria-label="Parts of ${i.name}"></button>` : html`<span class="twist"></span>`}<button class="link">${i.name}</button></td><td class="n">${amount(qty, i.unit)}</td><td class="n">${amount(all, i.unit)}</td><td class="n">${costText(i, all)}</td></tr>`,
      ...(wide ? inside.flatMap((l) => rows(l.child, l.qty, all * l.qty, level + 1, here)) : []),
    ];
  };
  const table = (of: string[]) => {
    const body = of.flatMap((k) => rows(k, 1, 1, 0, ""));
    return body.length ? html`<table class="pick bom"><thead><tr><th>Part</th><th class="n q">Quantity</th><th class="n q">In all</th><th class="n c">Cost</th></tr></thead><tbody>${body}</tbody></table>` : html`<p class="quiet">None.</p>`;
  };
  return html`<header><h1>Bill of materials</h1></header>
    ${tools([], "bom")}
    <p class="quiet">Costs here are for what is used, so part of a reel counts as part of its price. Buying shows whole packs.</p>
    <section><h2>The station</h2>${table([state.root])}</section>
    <section><h2>Trial pieces</h2>${table(state.items.filter((i) => i.trial).map((i) => i.key))}</section>`;
}

// ------------------------------------------------------------------ details

function orderDetail(o: Order): Html {
  const parts = [...Object.entries(o.parts).map(([k, q]) => [k, q, true] as const), ...Object.entries(o.needs).map(([k, q]) => [k, q, false] as const)];
  const later = [...orders.values()].filter((l) => l.after.includes(o.key) || (o.item && l.parts[o.item]));
  const gates = state.items.filter((i) => i.gate === o.key);
  const taken = o.status === "started" || o.status === "done";
  const left = o.ticked.filter((t) => !t).length;
  return html`
    <header><p class="number">${orderNumber(o.number)}</p><button class="close" data-close aria-label="Close"></button><h2>${o.name}</h2>
      <p>${badge(o.status)} <span class="quiet">${o.stage}${o.started_on && ` · started ${day(o.started_on)}`}${o.done_on && ` · done ${day(o.done_on)}`}</span></p></header>
    <p class="actions">
      ${o.status === "ready" && html`<button class="main" data-do="start">Start</button>`}
      ${o.status === "started" && html`<button class="main" data-do="finish" ${left > 0 && html`disabled`}>Finish</button>`}
      ${taken && html`<button data-do="reopen">Back to not started</button>`}
      ${o.status === "started" && left > 0 && html`<span class="quiet">${plural(left, "step")} to go</span>`}
    </p>
    ${o.waits.length > 0 && html`<section><h3>Waits for</h3><ul class="rows">${o.waits.map((w) =>
      w.kind === "hold" ? html`<li>${w.text}</li>`
      : w.kind === "order" ? html`<li>${orderLink(orders.get(w.order)!)}</li>`
      : html`<li>${itemLink(items.get(w.item)!)}<span class="quiet">${amount(w.short, items.get(w.item)!.unit)} short${w.coming > 0 && `, ${amount(w.coming, items.get(w.item)!.unit)} on its way`}</span></li>`)}</ul></section>`}
    ${o.note && html`<p class="note">${o.note}</p>`}
    <section><h3>Steps</h3><ol class="steps">${o.steps.map((s, n) => html`<li><label><input type="checkbox" data-step="${n}" ${o.ticked[n] && html`checked`} ${o.status !== "started" && html`disabled`} /><span>${prose(s)}</span></label></li>`)}</ol></section>
    ${parts.length > 0 && html`<section><h3>Parts</h3><table><thead><tr><th>Part</th><th class="n">Needs</th><th class="n">${taken ? "" : "Here"}</th></tr></thead><tbody>${parts.map(([k, q, used]) => {
      const i = items.get(k);
      if (!i) return html`<tr><td>${k}</td><td class="n">${amount(q)}</td><td></td></tr>`;
      const here = used ? i.free : i.arrived;
      return html`<tr><td>${itemLink(i)}${!used && html` <span class="quiet">not used up</span>`}</td><td class="n">${amount(q, i.unit)}</td><td class="n ${!taken && here < q && "short"}">${!taken && amount(here, i.unit)}</td></tr>`;
    })}</tbody></table></section>`}
    <section><h3><label for="note">Notes</label></h3><textarea id="note" rows="3" placeholder="Measurements, problems, changes">${o.my_note}</textarea></section>
    ${(later.length > 0 || gates.length > 0) && html`<section><h3>Opens the way to</h3><ul class="rows">${later.map((l) => html`<li>${orderLink(l)}</li>`)}${gates.length > 6 ? html`<li>Buying ${plural(gates.length, "part")}</li>` : gates.map((i) => html`<li><span>Buying: ${itemLink(i)}</span></li>`)}</ul></section>`}
    <p class="quiet foot">${o.source && html`File: <code>${o.source}</code><br />`}${issueLink(o.issue)}</p>`;
}

function itemDetail(i: Item): Html {
  const uses = [...orders.values()].filter((o) => o.parts[i.key] || o.needs[i.key]);
  const bought = state.purchases.filter((p) => p.item === i.key);
  return html`
    <header><p class="quiet">${i.category}</p><button class="close" data-close aria-label="Close"></button><h2>${i.name}</h2></header>
    <dl class="facts">
      ${i.mpn && html`<div><dt>Part number</dt><dd>${i.mpn}</dd></div>`}
      ${!i.dropped && html`<div><dt>Needed</dt><dd>${amount(i.needed || 1, i.unit)}</dd></div>`}
      <div><dt>${i.made ? "Made and free" : "Here and free"}</dt><dd>${amount(i.free, i.unit)}</dd></div>
      ${coming(i) > 0 && html`<div><dt>On its way</dt><dd>${amount(coming(i), i.unit)}</dd></div>`}
      ${i.made && html`<div><dt>Cost of one</dt><dd>${costText(i)}</dd></div>`}
    </dl>
    ${i.note && html`<p class="note">${i.note}</p>`}
    ${i.made && html`<section><h3>Made by</h3><ul class="rows">${makers(i.key).map((o) => html`<li>${orderLink(o)}${badge(o.status)}</li>`)}</ul></section>`}
    ${!i.made && !i.released && i.packs_to_buy > 0 && html`<p class="note warn">Don't order yet. First finish ${orderLink(orders.get(i.gate!)!)}.</p>`}
    ${!i.made && html`
      <section><h3>Price</h3><form id="price">
        <label>Price ${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`}, £ <input name="price" inputmode="decimal" value="${i.price ?? ""}" placeholder="unknown" /></label>
        <label>Shop <input name="supplier" value="${i.supplier}" /></label>
        <label class="wide">Link <input name="url" type="url" value="${i.url}" placeholder="https://" /></label>
        <p class="actions"><button>Save price</button>${i.url && html`<button type="button" class="link" data-url="${i.url}">Open the shop's page</button>`}${i.price_date && html`<span class="quiet">Checked ${day(i.price_date)}</span>`}</p>
      </form></section>
      <section><h3>Record a purchase</h3><form id="buy">
        <label>${i.pack === 1 ? "How many" : `Packs of ${amount(i.pack, i.unit)}`} <input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" /></label>
        <label>Paid in all, £ <input name="paid" inputmode="decimal" placeholder="unknown" /></label>
        <label>Date <input name="date" type="date" required value="${today()}" /></label>
        <label class="check"><input name="arrived" type="checkbox" /> It's already here</label>
        <p class="actions"><button>Record it</button><span class="quiet">This only notes it. It orders nothing.</span></p>
      </form></section>`}
    ${bought.length > 0 && html`<section><h3>Bought</h3><ul class="rows">${bought.map((p) => html`<li><span>${amount(p.qty, i.unit)}, ${p.paid === null ? "amount unknown" : money(p.paid)}<br /><span class="quiet">${day(p.ordered_on)}${p.arrived_on ? ` · arrived ${day(p.arrived_on)}` : ""}</span></span>
      <span>${!p.arrived_on && html`<button data-arrive="${p.id}">It arrived</button> `}<button data-unbuy="${p.id}">Remove</button></span></li>`)}</ul></section>`}
    ${uses.length > 0 && html`<section><h3>Used in</h3><ul class="rows">${uses.map((o) => html`<li>${orderLink(o)}<span class="quiet">${amount(o.parts[i.key] ?? o.needs[i.key]!, i.unit)}</span></li>`)}</ul></section>`}
    <p class="quiet foot">${issueLink(i.issue)}</p>`;
}

// ------------------------------------------------------------------ drawing

function draw(): void {
  nav.innerHTML = html`${PAGES.map(([k, name]) => html`<button data-page="${k}" ${page === k && html`aria-current="page"`}>${name}</button>`)}`.text;
  drawMain();
  drawDetail();
}

function drawMain(): void {
  const top = main.scrollTop;
  main.innerHTML = { next, orders: ordersPage, buying: buyingPage, bom: bomPage }[page]!().text;
  main.scrollTop = top;
}

function drawDetail(): void {
  const top = detail.scrollTop;
  const it = selected && (selected.kind === "order" ? orders.get(selected.key) : items.get(selected.key));
  if (!it) selected = null;
  detail.hidden = !it;
  detail.innerHTML = it ? (selected!.kind === "order" ? orderDetail(it as Order) : itemDetail(it as Item)).text : "";
  detail.scrollTop = top;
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
    if (step) detail.querySelector<HTMLElement>(`[data-step="${step}"]`)?.focus();
  }
  return true;
}

function select(kind: "order" | "item", key: string): void {
  selected = { kind, key };
  detail.scrollTop = 0;
  drawMain();
  drawDetail();
}

// ------------------------------------------------------------------ what the user does

document.addEventListener("click", async (event) => {
  const at = (event.target as Element).closest<HTMLElement>("button, tr[data-order], tr[data-item]");
  if (!at) return;
  const d = at.dataset;
  if (d.page) {
    [page, search] = [d.page, ""];
    main.scrollTop = 0;
    draw();
  } else if (d.filter) {
    if (d.filter === "unpriced") page = "buying";
    filter[page] = d.filter;
    main.scrollTop = 0;
    draw();
    main.querySelector<HTMLElement>(`[data-filter="${d.filter}"]`)?.focus();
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
  } else if ("close" in d) {
    selected = null;
    drawMain();
    drawDetail();
  } else if (d.do) {
    await apply({ do: d.do as "start" | "finish" | "reopen", order: selected!.key });
  } else if (d.arrive) {
    await apply({ do: "arrive", id: Number(d.arrive), date: today() });
  } else if (d.unbuy) {
    await apply({ do: "unbuy", id: Number(d.unbuy) });
  } else {
    const row = at.closest<HTMLElement>("[data-order], [data-item]");
    if (row?.dataset.order) select("order", row.dataset.order);
    else if (row?.dataset.item) select("item", row.dataset.item);
  }
});

document.addEventListener("input", (event) => {
  const at = event.target as HTMLInputElement;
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
    await apply({ do: "note", order: selected!.key, text: at.value }, false);
  } else if (at.dataset.step) {
    const o = orders.get(selected!.key)!;
    await apply({ do: "step", order: o.key, step: o.steps[Number(at.dataset.step)]!, done: at.checked });
  }
});

document.addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target as HTMLFormElement;
  const text = (name: string) => String(new FormData(form).get(name) ?? "").trim();
  const item = selected!.key;
  const pounds = readMoney(text(form.id === "price" ? "price" : "paid"));
  if (Number.isNaN(pounds)) return say("Write the amount like 12.50.", true);
  if (form.id === "price") {
    if (await apply({ do: "price", item, price: pounds, supplier: text("supplier"), url: text("url") })) say("Price saved.");
  } else {
    const arrived = text("arrived") === "on";
    if (await apply({ do: "buy", item, packs: Number(text("packs")), paid: pounds, supplier: items.get(item)!.supplier, date: text("date"), arrived })) say("Purchase recorded.");
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && selected && !(event.target as Element).matches("input, textarea")) {
    selected = null;
    drawMain();
    drawDetail();
  }
});

try {
  take(await api.load());
  open.add(`/${state.root}`);
  draw();
} catch (e) {
  say(String(e), true);
}

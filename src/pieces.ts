// Pieces that several pages are made of.

import { amount, day, html, Html, money, orderNumber, type Value } from "./format.ts";
import { markdown } from "./markdown.ts";
import { orderOf, partOf, project } from "./project.ts";
import { about } from "./screen.ts";
import type { Design, Order, Part, Source, Status } from "./types.ts";
import { ui } from "./ui.ts";
import { asks, isForeign, PHASE, STATUS, unknowns, unpricedOf } from "./work.ts";

export const badge = (s: Status) => html`<span class="badge ${s}">${STATUS[s]}</span>`;
export const orderLink = (o: Order) => html`<button class="link" data-order="${o.key}"><span class="number">${orderNumber(o.number)}</span> ${o.name}</button>`;
export const partLink = (i: Part) => html`<button class="link" data-part="${i.key}">${i.name}</button>`;
export const thumb = (i: Part | undefined) => html`<span class="thumb" ${i?.models.some((m) => m.path && !m.flat) && html`data-thumb="${i.key}"`}></span>`;
export const card = (title: string, body: Value, more: Value = "") => html`<section class="card"><div class="head"><span>${title}</span>${more}</div>${body}</section>`;
/** `of`: what `src/input.ts` finds the file by. */
export const printButton = (of: Html, file: string, look = "") => html`<button class="${look}" ${of} title="${file}"><svg aria-hidden="true"><use href="#nozzle"/></svg>Open in Bambu Studio</button>`;
export const none = (text: string) => html`<p class="pad muted">${text}</p>`;
export const and = (...of: Value[]) => of.filter(Boolean).flatMap((v, n) => (n ? [", ", v] : [v]));

/** Text with `code` in it. */
export const prose = (text: string) => text.split("`").map((t, n) => (n % 2 ? html`<code>${t}</code>` : html`${t}`));

/** Text in which a link can be clicked. */
export const linked = (text: string) => text.split(/(https:\/\/[^\s<>"')\]]*[^\s<>"')\].,;:!?])/).map((t, n) => (n % 2 ? html`<a href="${t}">${t}</a>` : html`${t}`));

/** The part may be gone from the list. */
export const designName = (part: string) => project.parts.get(part)?.name ?? part;
export const phaseBadge = (d: Design) => html`<span class="badge ready" title="How far the design is">${PHASE[d.phase]}</span>`;
export const designLink = (d: Design) => html`<button class="link" data-design="${d.part}">${designName(d.part)}</button>`;

/** The designs that wait for the user. */
export const asking = () => [...project.designs.values()].filter((d) => asks(d) && !project.parts.get(d.part)?.retired);

export const coming = (i: Part) => (i.made ? 0 : i.bought - i.arrived);

export function costText(i: Part, times = 1): Html {
  const { known, unpriced, foreign } = i.cost;
  const rest = unknowns(i.cost);
  if (!known && rest) return html`<span class="muted">${i.made ? (unpriced || foreign ? rest : "not designed yet") : isForeign(i) ? quote(i.sources[0]!) + (i.pack === 1 ? "" : ` for ${amount(i.pack, i.unit)}`) : "no price"}</span>`;
  return html`${rest && html`<span class="muted">at least </span>`}${money(known * times)}${rest && html` <span class="muted">+ ${rest}</span>`}`;
}

export const quote = ({ price, currency }: Source) => (price === null ? "price unknown" : money(price, currency));

/** Those of a works order or a part, or the box to write them in. */
export function commentsCard(of: { order: string } | { part: string }, text: string): Html {
  const inside = (body: Value, more: Value = "") => ("order" in of ? card("Comments", body, more) : html`<section><div class="head"><span>Comments</span>${more}</div>${body}</section>`);
  if (ui.commenting && JSON.stringify(ui.commenting.of) === JSON.stringify(of))
    return inside(html`<form id="comments"><textarea class="wide" name="comments" rows="${Math.min(Math.max(ui.commenting.text.split("\n").length + 1, 5), 20)}" aria-label="Comments, in Markdown" placeholder="Measurements, problems, decisions">${ui.commenting.text}</textarea><p class="actions"><button class="primary">Save</button><button type="button" data-comments="cancel">Cancel</button><span class="muted">Markdown: **bold**, - list, [link](https://…)</span></p></form>`);
  return inside(text && html`<div class="md">${markdown(text)}</div>`, html`<button class="small" data-comments="${JSON.stringify(of)}">${text ? "Edit" : "Write…"}</button>`);
}

/** Marks a part that nobody knows where to buy. */
export const sourceBadge = (i: Part) => i.no_source && html`<span class="badge started" title="${i.searched ? `Searched on ${day(i.searched.on)}. ${i.searched.note}` : "There is no shop and no link for it yet"}">${i.searched ? "nothing found" : "no source"}</span>`;

/** What an order still lacks: to be bought, on its way, or to be made. */
export function lacks(o: Order) {
  const parts = o.waits.flatMap((w) => (w.kind === "part" ? [{ i: partOf(w.part), short: w.short, buy: w.short - w.coming }] : []));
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
    designs: o.waits.flatMap((w) => (w.kind === "design" ? (project.designs.get(w.part) ?? []) : [])),
    trials: o.waits.flatMap((w) => (w.kind === "trial" ? (project.designs.get(w.part) ?? []) : [])),
    gone: o.waits.flatMap((w) => (w.kind === "missing" ? [w.key] : [])),
  };
}

/** A step to tick. */
export const stepRow = (o: Order, n: number) => html`<li><label><input type="checkbox" data-step="${n}" data-of="${o.key}" ${o.steps[n]!.done && html`checked`} ${o.status !== "started" && html`disabled`} /><span>${prose(o.steps[n]!.text)}</span></label></li>`;

/** What is on its way, by shop and day. */
export function deliveries(): Html[] {
  const by = Map.groupBy(project.state.purchases.filter((p) => !p.arrived_on), (p) => `${p.shop}\n${p.ordered_on}`);
  return [...by.values()].map((of) => about(project.parts.get(of[0]!.part)?.name ?? of[0]!.part) ?? card(`On its way: ${of[0]!.shop || "shop not noted"}, ${day(of[0]!.ordered_on)}`, html`<ul class="rows">${of.map((p) => {
    const i = project.parts.get(p.part);
    if (!i) return html`<li><span class="grow bad">${p.part}: not in the parts list</span></li>`;
    return html`<li data-part="${i.key}">${thumb(i)}<span class="grow">${partLink(i)}</span><span class="muted">${amount(p.quantity, i.unit)}</span><button class="small" data-arrive="${p.id}">Arrived</button></li>`;
  })}</ul>`, of.length > 1 && html`<button class="small" data-arrive="${of.map((p) => p.id).join(" ")}">All ${of.length} arrived</button>`));
}

/** The order that must be done before a part is bought. */
export function gateName(i: Part): string {
  const gate = project.orders.get(i.do_not_order_before!);
  return gate ? orderNumber(gate.number) : `${i.do_not_order_before}, which isn't there`;
}
export const packs = (i: Part, n: number) => (i.pack === 1 ? amount(n, i.unit) : `${amount(n)} × ${amount(i.pack, i.unit)}`);

/** What is wrong with one part or works order, on its own page. */
export const problemsOf = (what: "part" | "order", key: string) => project.state.problems.filter((p) => p[what] === key).map((p) => html`<p class="note ${p.soft ? "" : "warn"} problem">${prose(p.text)}<br /><span class="muted">${p.todo}</span></p>`);

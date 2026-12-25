// The details of a part, beside a list.

import { amount, day, html, Html, money, today } from "../format.ts";
import { modelCard } from "./model.ts";
import { badge, coming, commentsCard, costText, designLink, gateName, orderLink, partLink, phaseBadge, problemsOf, quote } from "../pieces.ts";
import { makers, orderOf, project } from "../project.ts";
import { about } from "../screen.ts";
import type { Part } from "../types.ts";
import { docked, ui } from "../ui.ts";

export const nothing = html`<div class="head"><span>Details</span></div><p class="pad muted">Click a part to see it.</p>`;

export function partDetail(i: Part): Html {
  about(i.name);
  const uses = [...project.orders.values()].filter((o) => o.parts[i.key] || o.needs[i.key]);
  const bought = project.state.purchases.filter((p) => p.part === i.key);
  const design = project.designs.get(i.key);
  return html`
    <header><div><p class="muted">${i.category}</p><h2>${i.name}</h2></div>${!docked() && html`<button class="icon" data-close aria-label="Close">✕</button>`}</header>
    ${modelCard(i)}
    ${problemsOf("part", i.key)}
    ${i.retired && html`<p class="note">${i.replaced_by && project.parts.has(i.replaced_by) ? html`Replaced by ${partLink(project.parts.get(i.replaced_by)!)}.` : "Not needed any more."}${i.bought > 0 && " What you bought of it stays recorded."}</p>`}
    <div class="actions edits"><button class="small" data-edit-part="${i.key}">Change…</button>${i.key !== project.state.root && html`<button class="small" data-retire="${i.key}">${i.retired ? "Bring back…" : "Retire…"}</button>`}${i.made && !i.retired && !design && !i.models.length && html`<button class="small" data-start-design="${i.key}">Start a design</button>`}</div>
    <dl class="facts">
      ${i.mpn && html`<div><dt>Part number</dt><dd>${i.mpn}</dd></div>`}
      ${i.material && html`<div><dt>Material</dt><dd>${i.material}</dd></div>`}
      ${i.bare_board && html`<div><dt>Bare board</dt><dd>Yes</dd></div>`}
      ${i.fits && html`<div><dt>Fits on a board</dt><dd>${i.fits.map((f) => html`<div>${f.value} ${footprint(f)}</div>`)}</dd></div>`}
      ${!i.retired && html`<div><dt>Needed</dt><dd>${amount(i.needed || (i.trial || i.key === project.state.root ? 1 : 0), i.unit)}</dd></div>`}
      <div><dt>${i.made ? "Made and free" : "Here and free"}</dt><dd>${amount(i.free, i.unit)}</dd></div>
      ${coming(i) > 0 && html`<div><dt>On its way</dt><dd>${amount(coming(i), i.unit)}</dd></div>`}
      ${i.made && html`<div><dt>Cost of one</dt><dd>${costText(i)}</dd></div>`}
    </dl>
    ${commentsCard({ part: i.key }, i.comments)}
    ${design && html`<section><div class="head"><span>Design</span></div><ul class="rows"><li><span class="grow">${designLink(design)}</span>${phaseBadge(design)}</li></ul></section>`}
    ${i.made && html`<section><div class="head"><span>Made by</span></div><ul class="rows">${makers(i.key).map((o) => html`<li><span class="grow">${orderLink(o)}</span>${badge(o.status)}</li>`)}</ul></section>`}
    ${i.on_board && html`<section><div class="head"><span>On the board</span></div><ul class="rows">${i.on_board.map((b) => html`<li><span class="grow">${b.parts.length ? b.parts.map((k) => html`<div>${partLink(project.parts.get(k)!)}</div>`) : html`<div class="bad">Unknown: ${b.mpn || b.value} ${footprint(b)}</div>`}<span class="muted">${b.references.join(", ")}</span></span><span class="muted">${b.references.length}</span></li>`)}</ul></section>`}
    ${!i.made && !i.released && i.packs_to_buy > 0 && html`<p class="note warn">Don't order yet. First finish ${project.orders.has(i.do_not_order_before!) ? orderLink(orderOf(i.do_not_order_before!)) : gateName(i)}.</p>`}
    ${!i.made && html`
      ${sourcesSection(i)}
      <section><div class="head"><span>Record a purchase</span></div><form id="buy">
        <label>${i.pack === 1 ? "How many" : `Packs of ${amount(i.pack, i.unit)}`} <input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" /></label>
        <label>Paid in all, £ <input name="paid" inputmode="decimal" placeholder="unknown" /></label>
        <label>Date <input name="date" type="date" required value="${today()}" /></label>
        <label class="check"><input name="arrived" type="checkbox" /> It's already here</label>
        <p class="actions"><button class="primary">Record it</button><span class="muted">This only notes it. It orders nothing.</span></p>
      </form></section>`}
    ${bought.length > 0 && html`<section><div class="head"><span>Bought</span></div><ul class="rows">${bought.map((p) => html`<li><span class="grow">${amount(p.quantity, i.unit)}, ${p.paid === null ? "amount unknown" : money(p.paid)}<br /><span class="muted">${day(p.ordered_on)}${p.arrived_on ? ` · arrived ${day(p.arrived_on)}` : ""}</span></span>
      <span>${!p.arrived_on && html`<button class="small" data-arrive="${p.id}">It arrived</button> `}<button class="small" data-unbuy="${p.id}">Remove</button></span></li>`)}</ul></section>`}
    ${uses.length > 0 && html`<section><div class="head"><span>Used in</span></div><ul class="rows">${uses.map((o) => html`<li><span class="grow">${orderLink(o)}</span><span class="muted">${amount(o.parts[i.key] ?? o.needs[i.key]!, i.unit)}</span>${(o.status === "waiting" || o.status === "ready") && html`<button class="small" data-edit-parts="${o.key}" title="Change how many it takes">Change…</button>`}</li>`)}</ul></section>`}`;
}

/** Without its library. */
const footprint = (f: { footprint: string }) => html`<span class="muted" title="${f.footprint}">${f.footprint.split(":").pop()!}</span>`;

const CURRENCIES = ["GBP", "EUR", "USD", "AUD", "CAD", "CHF", "CNY", "JPY"];

/** Where to buy a part: its sources, and one of them in a form. */
function sourcesSection(i: Part): Html {
  const at = ui.editing?.part === i.key ? ui.editing.source : undefined;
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
    ${i.sourcing === "no_shop" && (ui.searching === i.key
      ? html`<form id="searched"><label class="wide">Where did you search? <input name="note" /></label><p class="actions"><button>Note it</button><button type="button" data-searched="">Cancel</button></p></form>`
      : html`<p class="actions"><button class="small" data-searched="${i.key}">Searched, nothing found…</button></p>`)}
  </section>`;
}

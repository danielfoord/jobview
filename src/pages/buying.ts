// Buying: the parts that are bought.

import { amount, html, Html, money, plural } from "../format.ts";
import { coming, deliveries, gateName, none, packs, quote, sourceBadge, thumb } from "../pieces.ts";
import { partOf, project } from "../project.ts";
import { about } from "../screen.ts";
import type { Part } from "../types.ts";
import { basket, filter, found, ui } from "../ui.ts";
import { isForeign, tickedTotal, total } from "../work.ts";

export function shownParts(): Part[] {
  const pick: Record<string, (i: Part) => boolean> = {
    buy: (i) => i.packs_to_buy > 0,
    ticked: (i) => basket.has(i.key),
    way: (i) => coming(i) > 0,
    here: (i) => i.arrived > 0,
    unpriced: (i) => i.packs_to_buy > 0 && i.price === null && !isForeign(i),
    unsourced: (i) => i.no_source,
    all: () => true,
  };
  return project.state.parts.filter((i) => !i.made && pick[filter.buying!]!(i) && found(i.name, i.mpn, i.shop, i.category));
}

/** Under the list while something is ticked, whichever parts it shows. */
export const tickedBar = () => basket.size > 0 && html`<div class="ticked-bar" role="group" aria-label="Ticked parts"><span>${plural(basket.size, "part")} ticked</span><span class="amount grow">${tickedTotal([...basket].map((k) => partOf(k)))}</span><button data-untick>Clear</button><button class="primary" data-record>Record…</button></div>`;

export function buyingPage(): Html {
  const view = filter.buying!;
  const shown = shownParts();
  if (view === "way") return html`<div class="col">${shown.length ? deliveries() : none("Nothing is on its way.")}</div>`;
  if (!shown.length) return none(view === "ticked" ? "Nothing is ticked. Tick what you bought to record it together." : "None.");
  const dash = html`<span class="muted">–</span>`;
  const row = (i: Part) => about(i.name) ?? html`<tr data-part="${i.key}" class="${ui.selected === i.key && "on"} ${basket.has(i.key) && "ticked"}" aria-selected="${String(ui.selected === i.key)}">
    <td class="tick"><input type="checkbox" data-tick="${i.key}" tabindex="-1" aria-label="Tick ${i.name}" ${basket.has(i.key) && html`checked`} /></td>
    <td><div class="named">${thumb(i)}<span class="name" title="${i.name}">${i.name}</span>${i.retired ? html`<span class="badge">${retiredText(i)}</span>` : !i.released && i.packs_to_buy > 0 && html`<span class="badge started" title="Don't order it before this is done">after ${gateName(i)}</span>`}${sourceBadge(i)}</div></td>
    <td class="muted name">${ui.byShop ? i.category : i.shop}</td>
    <td class="n">${amount(i.needed, i.unit)}</td><td class="n">${i.arrived ? amount(i.arrived, i.unit) : dash}</td>
    <td class="n">${i.packs_to_buy ? packs(i, i.packs_to_buy) : dash}</td>
    <td class="n">${view === "unpriced" ? html`<input data-price="${i.key}" inputmode="decimal" placeholder="${i.pack === 1 ? "each" : `for ${amount(i.pack, i.unit)}`}" aria-label="Price of ${i.name}, £" />` : isForeign(i) ? html`<span title="Not in pounds, so not in the totals">${quote(i.sources[0]!)}</span>` : i.price === null ? dash : money(i.price)}</td>
    <td class="n">${i.price !== null && i.packs_to_buy > 0 && money(i.price * i.packs_to_buy)}</td></tr>`;
  const groups = [...Map.groupBy(shown, (i) => (ui.byShop ? i.shop || "Shop not chosen" : i.category))];
  return html`<table class="pick"><thead><tr><th class="tick"></th><th>Part</th><th class="shop">${ui.byShop ? "Kind" : "Shop"}</th><th class="n q">Needed</th><th class="n q">Here</th><th class="n q">To buy</th><th class="n p">Price</th><th class="n p">Cost</th></tr></thead>
    ${groups.map(([name, of]) => html`<tbody><tr class="part-head"><td class="tick"><input type="checkbox" data-tick-all="${of.map((i) => i.key).join("\n")}" tabindex="-1" aria-label="Tick all of ${name}" ${of.every((i) => basket.has(i.key)) && html`checked`} /></td><td colspan="2">${name}</td><td colspan="5" class="n">${total(of)}</td></tr>${of.map(row)}</tbody>`)}</table>`;
}

const retiredText = (i: Part) => (i.replaced_by ? "replaced" : "not needed");

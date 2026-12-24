// The list of works orders.

import { html, Html, orderNumber, type Value } from "../format.ts";
import { lacks, none } from "../pieces.ts";
import { project } from "../project.ts";
import type { Kind, Order } from "../types.ts";
import { filter, found, ui } from "../ui.ts";
import { KIND, stateText, STATUS } from "../work.ts";

const kindText = (o: Order) => (o.kind ? KIND[o.kind] : "");

/** Only for a list that has kinds. */
export function kindChoice(): Value {
  const there = new Set([...project.orders.values()].map((o) => o.kind));
  if (filter.kind === "all" && ![...there].some(Boolean)) return "";
  const options: [string, string][] = [["all", "Every kind"], ...(Object.entries(KIND) as [Kind, string][]).filter(([k]) => there.has(k) || filter.kind === k), ...(there.has(null) ? [["none", "No kind"] as [string, string]] : [])];
  return html`<select data-kind aria-label="Kind">${options.map(([k, name]) => html`<option value="${k}" ${filter.kind === k && html`selected`}>${name}</option>`)}</select>`;
}

export const shownOrders = () => [...project.orders.values()].filter((o) => (filter.orders === "all" || o.status === filter.orders) && (filter.kind === "all" || (o.kind ?? "none") === filter.kind) && found(orderNumber(o.number), o.name, o.stage, kindText(o)));

export function ordersList(): Html {
  const shown = shownOrders();
  if (!shown.length) return none("None.");
  return html`${project.state.stages.map((s, n) => {
    const of = shown.filter((o) => o.stage === s);
    return of.length > 0 && html`<div id="stage-${n}"><div class="head"><span>${s}</span></div><ul class="order-list">${of.map((o) => html`<li data-order="${o.key}" class="${ui.openOrder === o.key && "on"}" aria-current="${String(ui.openOrder === o.key)}">
      <span class="dot ${o.status}" title="${STATUS[o.status]}"></span><span class="number">${orderNumber(o.number)}</span><span class="grow"><span class="name">${o.name}</span><span class="muted name">${o.kind && `${KIND[o.kind]} · `}${stateText(o, lacks(o))}</span></span></li>`)}</ul></div>`;
  })}`;
}

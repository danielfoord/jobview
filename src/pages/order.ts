// One works order: its steps, its parts, and what it waits for.

import { amount, day, html, Html, orderNumber, plural, type Value } from "../format.ts";
import { modelCard } from "./model.ts";
import { badge, card, commentsCard, designLink, lacks, none, orderLink, partLink, phaseBadge, printButton, problemsOf, sourceBadge, stepRow, thumb } from "../pieces.ts";
import { makers, project } from "../project.ts";
import { about } from "../screen.ts";
import type { Order, Part } from "../types.ts";
import { opened } from "../ui.ts";
import { designedIn, KIND, mainAction, priced, stateText } from "../work.ts";

function missing(o: Order): Value {
  if (!o.waits.length) return "";
  const l = lacks(o);
  const line = (what: Value, more: Value) => html`<p><span>${what}</span><span class="muted">${more}</span></p>`;
  const list = (of: { i: Part; short: number }[]) => html`<ul class="rows">${of.map(({ i, short }) => html`<li>${thumb(i)}<span class="grow">${partLink(i)} ${sourceBadge(i)}</span><span class="muted">${amount(short, i.unit)} short</span></li>`)}</ul>`;
  const parts = [...l.make, ...l.buy, ...l.coming];
  return card("Waits for", html`<div class="pad missing">
      ${l.gone.map((k) => html`<p class="bad">${k}: not in the list</p>`)}
      ${l.holds.map((h) => html`<p>${h}</p>`)}
      ${l.designs.map((d) => html`<p><span>The design of ${designLink(d)}, until you approve it</span>${phaseBadge(d)}</p>`)}
      ${l.trials.map((d) => html`<p><span>The trial piece of ${designLink(d)}, which another order makes first</span>${phaseBadge(d)}</p>`)}
      ${l.orders.map((a) => html`<p>${orderLink(a)}${badge(a.status)}</p>`)}
      ${l.make.length > 0 && line(`${plural(l.make.length, "part")} to make`, `${l.make.filter(({ i }) => makers(i.key).some((m) => m.status === "ready")).length} ready to start`)}
      ${l.coming.length > 0 && line(`${plural(l.coming.length, "part")} on the way`, "")}
      ${l.buy.length > 0 && line(`${plural(l.buy.length, "part")} to buy`, priced(l.cost, l.unknown))}
      ${o.no_source.length > 0 && line(`${plural(o.no_source.length, "part")} without a source`, "no shop and no link")}
      ${l.now.length > 0 && html`<div class="actions"><button data-tick-order="${o.key}">Tick ${l.now.length === 1 ? "it" : `these ${l.now.length}`} in Buying</button>${l.now.length < l.buy.length && html`<span class="muted">${l.buy.length - l.now.length} can't be ordered yet</span>`}</div>`}
    </div>${parts.length > 0 && html`<details ${opened.has(o.key) && html`open`} data-details="${o.key}"><summary>Show ${plural(parts.length, "part")}</summary>${list(parts)}</details>`}`);
}

export function orderPage(o: Order): Html {
  about(`${orderNumber(o.number)} ${o.name}`);
  const takes = [...Object.entries(o.parts).map(([k, q]) => [k, q, true] as const), ...Object.entries(o.needs).map(([k, q]) => [k, q, false] as const)];
  const later = [...project.orders.values()].filter((l) => l.after.includes(o.key) || (o.makes && l.parts[o.makes]));
  const gates = project.state.parts.filter((i) => i.do_not_order_before === o.key);
  const taken = o.status === "started" || o.status === "done";
  const left = o.steps.filter((s) => !s.done).length;
  const next = mainAction(o.status, lacks(o));
  const designs = designedIn(o, [...project.orders.values()]).flatMap((k) => project.designs.get(k) ?? []);
  const part = o.makes && project.parts.get(o.makes);
  return html`
    <header class="doc"><div class="grow"><h1><span class="number">${orderNumber(o.number)}</span> ${o.name}</h1><span class="badge ${o.status}" title="${stateText(o, lacks(o))}">${stateText(o, lacks(o), true)}</span><p class="muted">${o.stage}${o.kind && ` · ${KIND[o.kind]}`}${o.started_on && ` · started ${day(o.started_on)}`}${o.done_on && ` · done ${day(o.done_on)}`}</p></div>
      <div class="actions">${o.print && printButton(html`data-print-of="${o.key}"`, o.print)}${taken && html`<button data-do="reopen">Back to not started</button>`}
      <button data-edit-order="${o.key}">Change…</button>${!taken && html`<button data-remove-order="${o.key}">Remove…</button>`}
      ${next === "start" && html`<button class="primary" data-do="start">Start</button>`}
      ${next === "buy" && html`<button class="primary" data-tick-order="${o.key}">Show what to buy</button>`}
      ${next === "finish" && html`<button class="primary" data-do="finish" ${left > 0 && html`disabled`}>Mark as done</button>`}</div></header>
    <div class="cols order">
      <div class="col">
        ${problemsOf("order", o.key)}
        ${card("Steps", html`<ol class="steps">${o.steps.map((_, n) => stepRow(o, n))}</ol>`, html`<span class="plain">${taken ? `${o.steps.length - left} of ${o.steps.length}` : "Start the order to tick them"}</span>`)}
        ${commentsCard({ order: o.key }, o.comments)}
        ${(later.length > 0 || gates.length > 0) && card("Opens the way to", html`<ul class="rows">${later.map((l) => html`<li><span class="grow">${orderLink(l)}</span>${badge(l.status)}</li>`)}${gates.length > 6 ? html`<li>Buying ${plural(gates.length, "part")}</li>` : gates.map((i) => html`<li><span>Buying: ${partLink(i)}</span></li>`)}</ul>`)}
        ${o.file && html`<p class="muted foot">File: <code>${o.file}</code> ${o.board && html`<button class="small" data-board-of="${o.key}" title="${o.board}"><svg aria-hidden="true"><use href="#boardview"/></svg>Open in BoardView</button>`}</p>`}
      </div>
      <div class="col">
        ${part && modelCard(part, !o.print)}
        ${missing(o)}
        ${designs.length > 0 && card(designs.length > 1 ? "Designs" : "Design", html`<ul class="rows">${designs.map((d) => html`<li><span class="grow">${designLink(d)}</span>${phaseBadge(d)}</li>`)}</ul>`)}
        ${(takes.length > 0 || !taken) && card("Parts", !takes.length ? none("It takes none.") : html`<table><thead><tr><th>Part</th><th class="n">Needs</th><th class="n">${taken ? "" : "Here"}</th></tr></thead><tbody>${takes.map(([k, q, used]) => {
          const i = project.parts.get(k);
          if (!i) return html`<tr><td class="bad">${k}: not in the parts list</td><td class="n">${amount(q)}</td><td></td></tr>`;
          const here = used ? i.free : i.arrived;
          return html`<tr><td><div class="named">${thumb(i)}<span>${partLink(i)}${!used && html` <span class="muted">not used up</span>`} ${!taken && sourceBadge(i)}</span></div></td><td class="n">${amount(q, i.unit)}</td><td class="n ${!taken && here < q - 1e-6 && "bad"}">${!taken && amount(here, i.unit)}</td></tr>`;
        })}</tbody></table>`, !taken && html`<button class="small" data-edit-parts="${o.key}">Change…</button>`)}
      </div>
    </div>`;
}

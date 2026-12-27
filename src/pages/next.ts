// What's next: the works orders to do and the parts to buy.

import { Html, html, money, orderNumber, plural, type Value } from "../format.ts";
import { and, asking, card, designLink, deliveries, lacks, none, orderLink, packs, partLink, quote, sourceBadge, stepRow, thumb } from "../pieces.ts";
import { project } from "../project.ts";
import { about } from "../screen.ts";
import type { Order, Part, Status } from "../types.ts";
import { asksText, isForeign, nextSteps, PHASE, shopping, total } from "../work.ts";

export function next(): Html {
  const all = [...project.orders.values()];
  const is = (s: Status) => all.filter((o) => o.status === s);
  const { spent_complete, to_spend_complete } = project.state.money;
  // Orders that nothing but shopping holds up, with nothing on the list that has to wait.
  const waiting = is("waiting").flatMap((o) => {
    about(o.name);
    const l = lacks(o);
    return l.now.length === l.buy.length && (l.buy.length || l.coming.length) && !l.make.length && !l.orders.length && !l.holds.length && !l.designs.length && !l.trials.length && !l.gone.length
      ? [{ o, buy: l.buy.map((p) => p.i), coming: l.coming.map((p) => p.i) }]
      : [];
  });
  const buy = shopping(waiting);
  const named = (of: Part[]) => (of.length > 2 ? plural(of.length, "part") : of.map((i) => i.name).join(" and "));
  const holds = is("waiting").flatMap((o) => {
    const [design] = lacks(o).designs;
    return o.hold || design ? [{ o, why: o.hold || `Its design isn't approved: ${PHASE[design!.phase].toLowerCase()}` }] : [];
  });
  const { spent, to_spend, unpriced, foreign, undesigned, paid_unknown } = project.state.money;
  const made = (o: Order) => (o.makes ? project.parts.get(o.makes) : undefined);
  const row = (o: Order, more: Value) => html`<li data-order="${o.key}">${thumb(made(o))}<span class="grow">${orderLink(o)}</span><span class="muted">${more}</span></li>`;
  return html`
    <dl class="totals">
      <div><dt>Works orders done</dt><dd>${is("done").length} of ${all.length}</dd></div>
      <div><dt>Spent</dt><dd>${!spent_complete && atLeast}${money(spent)}</dd><p>${paid_unknown > 0 && `+ ${plural(paid_unknown, "purchase")} without an amount`}</p></div>
      <div><dt>Still to buy</dt><dd>${!to_spend_complete && atLeast}${money(to_spend)}</dd><p>${!to_spend_complete && "+ "}${and(unpriced > 0 && html`<button class="link away" data-filter="unpriced">${plural(unpriced, "part")} without a price</button>`, foreign > 0 && `${plural(foreign, "part")} not priced in pounds`, undesigned > 0 && `${plural(undesigned, "order")} not designed`)}</p>${project.state.no_source > 0 && html`<p><button class="link away" data-filter="unsourced">${plural(project.state.no_source, "part")} without a source</button></p>`}</div>
    </dl>
    <div class="cols">
      <div class="col">
        ${asking().length > 0 && card("Waits for you", html`<ul class="rows">${asking().map((d) => html`<li data-design="${d.part}">${thumb(project.parts.get(d.part))}<span class="grow">${designLink(d)}${d.to_review && html`<br /><span class="muted">Revision ${d.to_review}: ${d.revisions.at(-1)!.what}</span>`}${d.decisions.filter((x) => d.to_settle.includes(x.key)).map((x) => html`<br /><span class="muted">${x.question}</span>`)}</span><span class="muted">${asksText(d)}</span></li>`)}</ul>`, html`<span class="plain">Designs</span>`)}
        ${is("started").length > 0 && card("In progress", is("started").map((o) => html`<ul class="rows">${row(o, `${o.steps.filter((s) => s.done).length} of ${plural(o.steps.length, "step")}`)}</ul><ol class="steps" aria-label="Next steps of ${orderNumber(o.number)}">${nextSteps(o.steps).map((n) => stepRow(o, n))}</ol>`))}
        ${card("Ready to start", is("ready").length ? html`<ul class="rows">${is("ready").map((o) => row(o, o.stage))}</ul>` : none(all.length ? "Nothing. Everything left waits for parts or other orders." : "No works orders yet. Add the first one in Works orders."))}
        ${waiting.length > 0 && card("Waiting for parts", html`<ul class="rows">${waiting.map(({ o, buy, coming }) => row(o, and(buy.length > 0 && named(buy), coming.length > 0 && `${named(coming)} on the way`)))}</ul>`)}
        ${holds.length > 0 && card("Not designed yet", html`<ul class="rows">${holds.map(({ o, why }) => html`<li data-order="${o.key}"><span class="grow">${orderLink(o)}<br /><span class="muted">${why}</span></span></li>`)}</ul>`)}
      </div>
      <div class="col">
        ${deliveries()}
        ${card("Buy next", buy.length ? html`<ul class="rows">${buy.map(buyRow)}</ul>` : none("Nothing right now."), buy.length > 0 && html`<span class="plain">${total(buy.map(({ i, packs }) => ({ ...i, packs_to_buy: packs })))}</span><button data-tick-parts="${buy.map(({ i }) => i.key).join("\n")}">Tick ${buy.length === 1 ? "it" : `these ${buy.length}`} in Buying</button>`)}
      </div>
    </div>`;
}

/** A part to buy, and the works orders that wait for it. */
const buyRow = ({ i, packs: n, for: of }: { i: Part; packs: number; for: Order[] }) => html`<li data-part="${i.key}">${thumb(i)}<span class="grow">${partLink(i)} ${sourceBadge(i)}<br /><span class="muted">For ${and(...of.slice(0, 6).map((o) => html`<button class="link number" data-order="${o.key}" title="${o.name}">${orderNumber(o.number)}</button>`), of.length > 6 && `${of.length - 6} more`)}</span></span><span class="muted">${packs(i, n)}, ${isForeign(i) ? quote(i.sources[0]!) + (n > 1 ? " each" : "") : i.price === null ? "no price" : money(i.price * n)}${i.packs_to_buy > n && html`<br />${packs(i, i.packs_to_buy)} for the whole build`}</span></li>`;

/** In front of a total that isn't complete. */
const atLeast = html`<small>at least </small>`;

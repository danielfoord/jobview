// The designs: how far each is, and what one is based on.

import { day, html, Html, plural, type Value } from "../format.ts";
import { asking, badge, card, designName, linked, none, orderLink, phaseBadge, thumb } from "../pieces.ts";
import { makers, project } from "../project.ts";
import { about } from "../screen.ts";
import type { Decision, Design, Finding, Phase, Requirement } from "../types.ts";
import { found, ui } from "../ui.ts";
import { asks, asksText, designOrders, PHASE } from "../work.ts";

export const shownDesigns = () => [...project.designs.values()].filter((d) => found(designName(d.part), PHASE[d.phase]));

export function designsList(): Html {
  const shown = shownDesigns();
  if (!shown.length) return none(ui.search ? "None." : "None yet.");
  const waits = new Set(asking().map((d) => d.part));
  return html`<ul class="order-list">${shown.map((d) => html`<li data-design="${d.part}" class="${ui.openDesign === d.part && "on"}" aria-current="${String(ui.openDesign === d.part)}">
    <span class="dot ${waits.has(d.part) && "started"}" title="${waits.has(d.part) ? "Waits for you" : ""}"></span><span class="grow"><span class="name">${designName(d.part)}</span><span class="muted name">${PHASE[d.phase]}${waits.has(d.part) && ` · ${asksText(d)}`}</span></span></li>`)}</ul>`;
}

export const noDesigns = html`<div class="pad"><p>A design keeps what a part is based on: what it has to do, what was found out, and what was decided.</p><p class="muted">Begin one at a part that is made, in the bill of materials, or ask Claude Code: “Let's design the lid.”</p></div>`;

/** Which phases are behind it, and which one it is in. */
function phases(now: Phase): Html {
  const all = Object.keys(PHASE) as Phase[];
  return html`<ol class="phases" aria-label="Phases">${all.map((p, n) => html`<li class="${n < all.indexOf(now) && "done"}" ${p === now && html`aria-current="step"`}>${PHASE[p]}</li>`)}</ol>`;
}

export function designPage(d: Design): Html {
  about(designName(d.part));
  const part = project.parts.get(d.part);
  const all = [...project.orders.values()];
  const orders = [...designOrders(d.part, all), ...makers(d.part)];
  const n = asks(d);
  return html`
    <header class="doc">${part?.models.length ? thumb(part) : ""}<div class="grow"><h1>${designName(d.part)}</h1>${phaseBadge(d)}<p class="muted">${n ? `Waits for you: ${asksText(d)}` : "Nothing waits for you"}</p></div>
      <div class="actions">${part && html`<button data-part="${d.part}">Show the part</button>`}</div></header>
    ${phases(d.phase)}
    <div class="cols order">
      <div class="col">
        ${card("Questions", d.decisions.length ? html`<ul class="entries">${[...d.decisions].sort((a, b) => Number(!!a.chosen) - Number(!!b.chosen)).map((x) => question(d, x))}</ul>` : none("None so far."))}
        ${card("Requirements", html`${d.requirements.length ? html`<ul class="entries">${d.requirements.map((r) => requirement(d, r))}</ul>` : none("None yet. What does the part have to do?")}${writing(d, "") && requirementForm()}`, !writing(d, "") && html`<button class="small" data-requirement="">Add…</button>`)}
      </div>
      <div class="col">
        ${card("Still needed", html`<ul class="entries">${d.missing.map((m) => html`<li>${m}</li>`)}</ul>`, html`<span class="plain">${PHASE[d.phase]}</span>`)}
        ${card("Findings", d.findings.length ? html`<ul class="entries">${d.findings.map(finding)}</ul>` : none("Nothing yet that the design depends on."))}
        ${orders.length > 0 && card("Works orders", html`<ul class="rows">${orders.map((o) => html`<li><span class="grow">${orderLink(o)}</span>${badge(o.status)}</li>`)}</ul>`)}
      </div>
    </div>`;
}

/** The user is writing about this one of the design. */
const writing = (d: Design, key: string) => ui.designing?.part === d.part && ui.designing.key === key;
const entry = (key: string, body: Value) => html`<li><span class="number">${key}</span><div class="grow">${body}</div></li>`;

function question(d: Design, x: Decision): Html {
  const chosen = writing(d, x.key) && !x.chosen ? ui.designing!.chosen : null;
  const why = html`<form id="settle"><label class="wide">Why ${chosen}? <textarea name="text" rows="2" required>${ui.designing?.text}</textarea></label><p class="actions"><button class="primary">Settle it</button><button type="button" data-leave>Cancel</button></p></form>`;
  return entry(x.key, html`<p class="asked"><b>${x.question}</b>${x.chosen && html`<button class="small" data-open-again="${x.key}">Open again</button>`}</p>
    ${x.options.length > 0 ? html`<ul class="options">${x.options.map((o) => {
      const is = o.name === (x.chosen || chosen);
      return html`<li class="${is && "on"}"><span class="grow">${o.name}${o.about && html`<br /><span class="muted">${linked(o.about)}</span>`}</span>${x.chosen ? is && html`<span class="badge done">Chosen</span>` : !is && html`<button class="small" data-choose="${x.key}" data-option="${o.name}" aria-label="Choose ${o.name}">Choose…</button>`}</li>`;
    })}</ul>` : html`<p class="muted">No options yet.</p>`}
    ${chosen !== null && why}
    ${x.chosen && html`<p class="muted">${linked(x.why)}${x.decided_on && ` (${day(x.decided_on)})`}</p>`}`);
}

function requirement(d: Design, r: Requirement): Html {
  if (writing(d, r.key)) return entry(r.key, requirementForm());
  return entry(r.key, html`<p>${r.text}</p><p class="origin">${r.source ? html`<span class="muted grow">From ${linked(r.source)}</span>` : html`<span class="grow"><span class="badge started">Assumption</span></span><button class="small" data-accept="${r.key}" title="It is so: you are its source">Accept</button>`}<button class="small" data-requirement="${r.key}">Change…</button></p>`);
}

const requirementForm = () => html`<form id="requirement"><label class="wide">What the part has to do <textarea name="text" rows="2" required>${ui.designing!.text}</textarea></label><label class="wide">Where that comes from <input name="source" value="${ui.designing!.source}" placeholder="not known: it is an assumption" /></label><p class="actions"><button class="primary">Save</button><button type="button" data-leave>Cancel</button></p></form>`;

const finding = (f: Finding) => entry(f.key, html`<p>${f.question}</p>${f.answer ? html`<p><b>${linked(f.answer)}</b></p>` : html`<p><span class="badge ${f.not_known && "started"}">${f.not_known ? "Not known" : "To be found out"}</span></p>`}${f.source && html`<p class="muted">From ${linked(f.source)}</p>`}`);

/** For the status bar. */
export const designsText = () => `${plural(shownDesigns().length, "design")}${asking().length ? `, ${asking().length} waiting for you` : ""}`;

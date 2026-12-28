// The designs: how far each is, and what one is based on.

import { day, html, Html, plural, type Value } from "../format.ts";
import { asking, badge, card, designName, linked, none, orderLink, phaseBadge, printButton, thumb } from "../pieces.ts";
import { makers, project } from "../project.ts";
import { about } from "../screen.ts";
import type { Check, Decision, Design, Finding, Phase, Requirement, Revision, Tried } from "../types.ts";
import { found, ui } from "../ui.ts";
import { asks, asksText, checkText, designOrders, inTheWay, PHASE } from "../work.ts";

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
  return html`<ol class="phases" aria-label="Phases">${all.map((p, n) => html`<li class="${(n < all.indexOf(now) || now === "released") && "done"}" ${p === now && html`aria-current="step"`}>${PHASE[p]}</li>`)}</ol>`;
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
    ${d.to_try && trial(d)}
    ${d.revisions.length > 0 && revisions(d)}
    <div class="cols order">
      <div class="col">
        ${card("Questions", d.decisions.length ? html`<ul class="entries">${[...d.decisions].sort((a, b) => Number(!!a.chosen) - Number(!!b.chosen)).map((x) => question(d, x))}</ul>` : none("None so far."))}
        ${card("Requirements", html`${d.requirements.length ? html`<ul class="entries">${d.requirements.map((r) => requirement(d, r))}</ul>` : none("None yet. What does the part have to do?")}${writing(d, "") && requirementForm()}`, !writing(d, "") && html`<button class="small" data-requirement="">Add…</button>`)}
      </div>
      <div class="col">
        ${d.missing.length > 0 && card("Still needed", html`<ul class="entries">${d.missing.map((m) => html`<li>${m}</li>`)}</ul>`, html`<span class="plain">${PHASE[d.phase]}</span>`)}
        ${card("Findings", d.findings.length ? html`<ul class="entries">${d.findings.map(finding)}</ul>` : none("Nothing yet that the design depends on."))}
        ${orders.length > 0 && card("Works orders", html`<ul class="rows">${orders.map((o) => html`<li><span class="grow">${orderLink(o)}</span>${badge(o.status)}</li>`)}</ul>`)}
      </div>
    </div>`;
}

/** What JobView can show: src-tauri/domain/src/design.rs. The STEP file first, which has the true shape. */
const models = (r: Revision) => r.files.filter((f) => /\.(step|stp|stl|obj|3mf)$/i.test(f.file)).sort((a, b) => Number(!/\.ste?p$/i.test(a.file)) - Number(!/\.ste?p$/i.test(b.file)));
const isPrint = (file: string) => /\.(3mf|stl)$/i.test(file);
const printOf = (d: Design, r: Revision, file: string) => printButton(html`data-print="${d.part}" data-revision="${r.number}" data-file="${file}"`, file, "small");
const base = (file: string) => file.split("/").pop()!;
const VERDICT = { approved: ["Approved", "done"], sent_back: ["Sent back", ""] } as const;
const TRIED = { passed: ["Trial piece passed", "done"], failed: ["Trial piece failed", "wrong"], skipped: ["No trial piece", ""] } as const;
const tried = (r: Revision) => (r.trial ? html` <span class="badge ${TRIED[r.trial.outcome][1]}">${TRIED[r.trial.outcome][0]}</span>` : "");
const verdict = (r: Revision) => (r.verdict ? html`<span class="badge ${VERDICT[r.verdict][1]}">${VERDICT[r.verdict][0]}</span>` : "");

function check(c: Check): Html {
  const { badge, look, who } = checkText(c);
  const unknown = c.test === "fits" && !c.outcome && !project.state.printer && "JobView doesn't know your printer yet. Tell Claude Code which one you have.";
  const says = c.says || unknown;
  return html`<li><span class="grow">${c.about}${says && html`<br /><span class="muted">${linked(says)}</span>`}${c.despite && html`<br /><span class="bad">JobView found: ${c.despite}</span>`}</span><span class="muted who">${who}</span><span class="badge ${look}">${badge}</span></li>`;
}

/** The newest revision beside the one before, and what the user says of it. */
function revisions(d: Design): Html {
  const [last, before] = d.revisions.toReversed() as [Revision, Revision?];
  const files = models(last);
  const file = files.find((f) => f.file === ui.looking) ?? files[0];
  const changed = d.changed.length > 0;
  const view = (r: Revision) => {
    const it = r === last ? file : (models(r).find((f) => f.file === file?.file) ?? models(r)[0]);
    return html`<figure><div class="view" ${it && html`data-view="${d.part}" data-revision="${r.number}" data-file="${it.file}" data-digest="${it.digest}"`}>${!it && html`<p>It has no model.</p>`}</div><figcaption><span class="grow">Revision ${r.number}</span>${it && isPrint(it.file) && printOf(d, r, it.file)}${it && html`<button class="small" data-stepview="${d.part}" data-revision="${r.number}" data-file="${it.file}"><svg aria-hidden="true"><use href="#stepview"/></svg>Open in StepView</button>`}</figcaption></figure>`;
  };
  const state = changed ? html`<span class="badge started">Changed since</span>` : d.to_review ? html`<span class="badge started">Waits for you</span>` : html`${verdict(last)}${tried(last)}`;
  const why = changed ? "Its files changed, so there has to be a new revision." : d.to_review ? "The first one can be made once you approve." : last.verdict ? "" : "It can't be approved yet: see what is still needed.";
  const sending = writing(d, String(last.number));
  return html`<section class="card revision">
    <div class="head"><span>Revision ${last.number}</span><span class="plain">${day(last.made_on)}</span></div>
    <div class="pad"><p class="asked"><b>${linked(last.what)}</b>${state}</p>${last.comment && html`<p class="muted">You said: ${linked(last.comment)}</p>`}${last.trial && html`<p class="muted">${TRIED[last.trial.outcome][0]} (${day(last.trial.on)}): ${linked(last.trial.says)}</p>`}</div>
    ${file && html`<div class="compare">${view(last)}${before && view(before)}</div>`}
    <div class="model-bar">${files.length > 1 && html`<div class="group" role="group" aria-label="File in the view">${files.map((f) => html`<button class="small" data-look="${f.file}" aria-pressed="${String(f === file)}" title="${f.file}">${base(f.file)}</button>`)}</div>`}${file && html`<button class="small" data-fit>Fit</button>`}</div>
    <ul class="files">${last.files.map((f) => html`<li><code>${f.file}</code>${d.changed.includes(f.file) && html` <span class="bad">changed since, or gone</span>`}</li>`)}</ul>
    ${d.checks.length > 0 && html`<ul class="rows checks" aria-label="Checks">${d.checks.map(check)}</ul>`}
    ${sending
      ? html`<form id="send-back"><label class="wide">What has to be different? <textarea name="text" rows="2" required>${ui.designing!.text}</textarea></label><p class="actions"><button class="primary">Send it back</button><button type="button" data-leave>Cancel</button></p></form>`
      : html`<div class="pad actions">${last.verdict !== "approved" && html`<button class="${d.to_review && "primary"}" data-approve="${last.number}" ${(changed || d.checks.some(inTheWay) || !(last.verdict || d.to_review)) && html`disabled`}>${last.verdict ? "Approve after all" : "Approve"}</button>`}${last.verdict !== "sent_back" && html`<button data-send-back="${last.number}">Send back…</button>`}<span class="muted">${why}</span></div>`}
    ${before && html`<ul class="rows earlier">${d.revisions.slice(0, -1).reverse().map((r) => html`<li><span class="number">${r.number}</span><span class="grow">${linked(r.what)}${r.comment && html`<br /><span class="muted">You said: ${linked(r.comment)}</span>`}${r.trial && html`<br /><span class="muted">${linked(r.trial.says)}</span>`}</span>${r.trial ? tried(r) : verdict(r)}<span class="muted">${day(r.reviewed_on ?? r.made_on)}</span></li>`)}</ul>`}
  </section>`;
}

/** The first one that is made from the approved files: what to measure on it, and how it went. */
function trial(d: Design): Html {
  const open = d.requirements.filter((r) => d.assumptions.includes(r.key));
  const unknown = d.findings.filter((f) => d.not_known.includes(f.key));
  const last = d.revisions.at(-1)!;
  const prints = last.files.filter((f) => isPrint(f.file));
  if (writing(d, "trial")) {
    const { chosen, text, measured } = ui.designing!;
    const says = { passed: "What did you measure and try?", failed: "What is wrong with it?", skipped: "Why is none needed?" }[chosen as Tried];
    return card("Trial piece", html`<form id="trial">${chosen === "passed" && open.map((r) => html`<label class="wide">${r.key} ${r.text} <input name="${r.key}" value="${measured?.[r.key] ?? ""}" placeholder="what you measured" required /></label>`)}<label class="wide">${says} <textarea name="text" rows="2" required>${text}</textarea></label><p class="actions"><button class="primary">Save</button><button type="button" data-leave>Cancel</button></p></form>`);
  }
  return card("Trial piece", html`<div class="pad"><p>Make one, and measure it before you make the rest.${(open.length > 0 || unknown.length > 0) && " It has to show:"}</p></div>
    ${(open.length > 0 || unknown.length > 0) && html`<ul class="entries">${open.map((r) => entry(r.key, html`<p>${r.text}</p>`))}${unknown.map((f) => entry(f.key, html`<p>${f.question}</p>`))}</ul>`}
    ${prints.length > 0 && html`<ul class="rows">${prints.map((f) => html`<li><code class="grow">${base(f.file)}</code>${printOf(d, last, f.file)}</li>`)}</ul>`}
    <div class="pad actions"><button class="primary" data-tried="passed">It is right…</button><button data-tried="failed">It isn't right…</button><button data-tried="skipped">None needed…</button></div>`);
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

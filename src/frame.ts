// What is around every page: the list of pages, the toolbar, the notice of problems and the status bar.

import * as api from "./api.ts";
import * as changes from "./changes.ts";
import { $, nav, searchBox, status, tools } from "./dom.ts";
import * as edit from "./edit.ts";
import { html, Html, plural, sum, type Value } from "./format.ts";
import { shownParts } from "./pages/buying.ts";
import { designsText } from "./pages/designs.ts";
import { kindChoice, shownOrders } from "./pages/orders.ts";
import { asking, prose } from "./pieces.ts";
import { partOf, project } from "./project.ts";
import { screen } from "./screen.ts";
import type { Status } from "./types.ts";
import { basket, filter, past, ui } from "./ui.ts";
import { asks, tickedTotal, total, unknowns } from "./work.ts";

export const PAGES: [string, string][] = [["next", "What's next"], ["orders", "Works orders"], ["buying", "Buying"], ["bom", "Bill of materials"], ["designs", "Designs"], ["commits", "Changes"]];

const ICONS: Record<string, string> = {
  next: "M5 4.5v15M5 5h13l-2.5 4 2.5 4H5",
  orders: "M7 4.5h10a1.5 1.5 0 0 1 1.5 1.5v14h-13V6A1.5 1.5 0 0 1 7 4.5zM9 9.5h6M9 13h6M9 16.5h3.5",
  buying: "M3.5 5h2.5l2 10.5h9.5l2-7.5H6.800M9.5 19.5h.01M16.5 19.5h.01",
  bom: "M5 5h5v4H5zM14 10h5v4h-5zM14 16.5h5v4h-5zM7.5 9v9.5H14M7.5 12H14",
  designs: "M4.5 19.5l1-4.5L15.5 5l3.5 3.5L9 18.5zM13 7.5l3.5 3.5M13 19.5h6.5",
  commits: "M12 3.500v5M12 15.5v5M12 8.500a3.500 3.500 0 1 0 0 7a3.500 3.500 0 1 0 0-7",
};

const choice = (name: string, value: string, options: [string, string][], now: string) =>
  html`<div class="group" role="group" aria-label="${name}">${options.map(([k, text]) => html`<button data-${value}="${k}" aria-pressed="${String(now === k)}">${text}</button>`)}</div>`;

/** What the toolbar has for each page. */
function toolbar(): Html {
  const save = html`<button data-export title="Save this list as a spreadsheet (⇧⌘E)">Spreadsheet…</button>`;
  if (ui.page === "orders") return html`${choice("Show", "filter", [["all", "All"], ["ready", "Ready"], ["started", "Started"], ["waiting", "Waiting"], ["done", "Done"]], filter.orders!)}${kindChoice()}<button data-edit-order="" title="Add a works order (⇧⌘N)">Add…</button>${save}`;
  if (ui.page === "bom") return save;
  if (ui.page !== "buying") return html``;
  return html`${choice("Show", "filter", [["buy", "To buy"], ["ticked", "Ticked"], ["way", "On its way"], ["here", "Here"], ["unpriced", "No price"], ["unsourced", "No source"], ["all", "All"]], filter.buying!)}
    ${choice("Sort by", "by", [["kind", "By kind"], ["shop", "By shop"]], ui.byShop ? "shop" : "kind")}
    <button data-edit-part="" title="Add a part to buy (⌘N)">Add…</button>${save}<button data-record ${!basket.size && html`disabled`} title="Record the ticked parts as bought (⌘B)">Record purchases…</button>`;
}

/** Every pane by itself: one that fails says so in its own place, and the others are still drawn. */
export const drawn = (name: string, draw: () => Html) => screen(name, draw, api.log);
export const pageName = () => PAGES.find(([k]) => k === ui.page)![1];

export function drawTools(): void {
  tools.innerHTML = toolbar().text;
  $<HTMLButtonElement>("back").disabled = !past.length;
  searchBox.hidden = ui.page === "next" || ui.page === "commits";
  if (searchBox.value !== ui.search) searchBox.value = ui.search;
}

export function drawNav(): void {
  const all = [...project.orders.values()];
  const count: Record<string, number> = { orders: all.filter((o) => o.status === "ready" || o.status === "started").length, buying: project.state.parts.filter((i) => i.packs_to_buy > 0).length, designs: asking().reduce((n, d) => n + asks(d), 0), commits: changes.uncommitted() };
  nav.innerHTML = drawn("The list of pages", () => html`<div class="head"><span>${project.state.name}</span></div>
    <ul>${PAGES.map(([k, name]) => html`<li><button data-page="${k}" title="${name}" ${ui.page === k && html`aria-current="page"`}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[k]}"/></svg><span class="grow">${name}</span>${count[k] ? html`<span class="count">${count[k]}</span>` : ""}</button></li>`)}</ul>
    <div class="head"><span>Progress</span></div>
    <ul class="stages">${project.state.stages.map((s) => {
      const of = all.filter((o) => o.stage === s);
      const n = (x: Status) => of.filter((o) => o.status === x).length;
      const parts = (["done", "started", "ready", "waiting"] as const).filter((x) => n(x));
      return html`<li><button data-stage="${s}" title="${parts.map((x) => `${n(x)} ${x}`).join(", ")}"><span class="grow">${s}</span><span class="muted">${n("done")}/${of.length}</span><span class="bar">${parts.map((x) => html`<i class="${x}" style="flex:${n(x)}"></i>`)}</span></button></li>`;
    })}</ul>`).text;
}

/** On every page, since the figures on any of them may be wrong. */
export function problemsNotice(): Value {
  const [first, ...rest] = project.state.problems;
  if (!first) return "";
  // Those that only point out what is unfinished come last, and are shown where they belong.
  const text = first.soft ? `${plural(project.state.problems.length, "gap")} in the list.` : html`${prose(first.text)}${rest.length > 0 && ` And ${plural(rest.length, "more problem")}.`}`;
  return html`<p class="notice ${!first.soft && "wrong"}" role="${first.soft ? "status" : "alert"}"><span class="grow">${text}</span><button class="small" data-problems>What to do…</button></p>`;
}

export function drawStatus(): void {
  const { spent, to_spend, unpriced, foreign, undesigned, paid_unknown } = project.state.money;
  const all = [...project.orders.values()];
  const left = {
    next: () => "",
    orders: () => `${plural(shownOrders().length, "works order")}, ${all.filter((o) => o.status === "done").length} of ${all.length} done`,
    buying: () => {
      const shown = shownParts();
      const ticked = [...basket].map((k) => partOf(k));
      const cost = (all: string) => all && `: ${all}`;
      return `${plural(shown.length, "part")}${cost(total(shown))}${ticked.length ? `  ·  ${ticked.length} ticked${cost(tickedTotal(ticked))}` : ""}${filter.buying === "unpriced" ? "  ·  Write a price and press Tab for the next one" : ""}`;
    },
    bom: () => "Costs are for what is used: part of a reel counts as part of its price",
    designs: designsText,
    commits: () => project.state.project,
  }[ui.page]!();
  const [text, bad] = changes.inShort();
  const last = (path: string) => path.split(/[\\/]/).pop();
  status.innerHTML = html`<span class="grow">${left || `Spent ${sum(spent, paid_unknown ? `${plural(paid_unknown, "purchase")} without an amount` : "")}, still to buy ${sum(to_spend, unknowns({ unpriced, foreign, undesigned }))}`}</span>
    ${edit.waits() > 0 && html`<button class="link waiting" data-waiting title="See them, and make them together">${plural(edit.waits(), "change")} not made yet</button>`}<button class="link ${bad && "bad"}" data-page="commits" title="${project.state.project}">Project: ${last(project.state.project)}${text && `, ${text}`}</button>${!api.hasMenu() && html`<button class="link" data-start="new">New project</button><button class="link" data-start="open">Open folder</button><button class="link" data-log>Error log</button><button class="link" data-claude>Claude Code</button><button class="link" data-updates>Check for updates</button>`}`.text;
}

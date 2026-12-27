// Drawing the window from the project and what the user is looking at.

import * as api from "./api.ts";
import * as changes from "./changes.ts";
import { $, detail, list, main, status } from "./dom.ts";
import { Html, html } from "./format.ts";
import { drawn, drawNav, drawStatus, drawTools, pageName, problemsNotice } from "./frame.ts";
import { bomPage } from "./pages/bom.ts";
import { designPage, designsList, noDesigns, shownDesigns } from "./pages/designs.ts";
import { buyingPage, tickedBar } from "./pages/buying.ts";
import { place } from "./pages/model.ts";
import { next } from "./pages/next.ts";
import { orderPage } from "./pages/order.ts";
import { ordersList, shownOrders } from "./pages/orders.ts";
import { nothing, partDetail } from "./pages/part.ts";
import { asking, card, none } from "./pieces.ts";
import { project } from "./project.ts";
import { fillThumbs } from "./thumbs.ts";
import { basket, docked, ui } from "./ui.ts";

export function draw(): void {
  for (const k of basket) if (!project.parts.has(k)) basket.delete(k);
  if (ui.openOrder && !project.orders.has(ui.openOrder)) ui.openOrder = null;
  if (ui.page === "orders") ui.openOrder ??= (shownOrders().find((o) => o.status === "started") ?? shownOrders().find((o) => o.status === "ready") ?? shownOrders()[0])?.key ?? null;
  if (ui.openDesign && !project.designs.has(ui.openDesign)) ui.openDesign = null;
  // What it was about is gone, or was decided meanwhile.
  const about = ui.designing && project.designs.get(ui.designing.part);
  if (ui.designing && !(about && (!ui.designing.key || about.requirements.some((r) => r.key === ui.designing!.key) || about.to_settle.includes(ui.designing.key) || (about.to_try && ui.designing.key === "trial") || about.revisions.at(-1)?.number === Number(ui.designing.key)))) ui.designing = null;
  if (ui.page === "designs") ui.openDesign ??= (asking()[0] ?? shownDesigns()[0])?.part ?? null;
  drawNav();
  drawTools();
  drawList();
  drawMain();
  drawDetail();
}

/** Keeps the list where it was scrolled to. */
export function fill(where: HTMLElement, what: Html): void {
  const at = [where, ...where.querySelectorAll(".col")].map((e) => e.scrollTop);
  where.innerHTML = what.text;
  [where, ...where.querySelectorAll(".col")].forEach((e, n) => (e.scrollTop = at[n] ?? 0));
}

export function drawList(): void {
  const [name, what] = ui.page === "designs" ? ["Designs", designsList] as const : ["Works orders", ordersList] as const;
  list.hidden = ui.page !== "orders" && (ui.page !== "designs" || !project.designs.size);
  list.ariaLabel = name;
  fill(list, list.hidden ? html`` : drawn(`The list of ${name.toLowerCase()}`, what));
}

export function drawMain(): void {
  const order = ui.openOrder && project.orders.get(ui.openOrder);
  const design = ui.openDesign && project.designs.get(ui.openDesign);
  const what = () => (ui.page === "designs" ? (design ? designPage(design) : noDesigns) : ui.page === "orders" ? (order ? orderPage(order) : none("No works order is chosen.")) : { next, buying: () => html`${buyingPage()}${tickedBar()}`, bom: bomPage, commits: () => changes.page(project.state.project, card) }[ui.page]!());
  main.className = ui.page;
  fill(main, html`${problemsNotice()}${drawn(pageName(), what)}`);
  try {
    place(main);
    fillThumbs(project.parts);
  } catch (e) {
    // The pictures: the page is there without them.
    api.log(`The pictures can't be shown. ${e}`);
  }
  try {
    drawStatus();
  } catch (e) {
    status.textContent = "";
    api.log(`The status bar can't be shown. ${e}`);
  }
}

export function drawDetail(): void {
  const it = ui.selected ? project.parts.get(ui.selected) : undefined;
  if (!it) ui.selected = null;
  detail.hidden = !it && !docked();
  fill(detail, it ? drawn(it.name, () => partDetail(it)) : nothing);
  try {
    place(detail);
  } catch (e) {
    api.log(`The model of ${ui.selected} can't be shown. ${e}`);
  }
  for (const split of document.querySelectorAll<HTMLElement>("[data-split]")) split.hidden = $(split.dataset.split!).hidden;
}

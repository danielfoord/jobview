// Drawing the window from the project and what the user is looking at.

import * as api from "./api.ts";
import * as changes from "./changes.ts";
import { $, detail, list, main, status } from "./dom.ts";
import { Html, html } from "./format.ts";
import { drawn, drawNav, drawStatus, drawTools, pageName, problemsNotice } from "./frame.ts";
import { bomPage } from "./pages/bom.ts";
import { buyingPage, tickedBar } from "./pages/buying.ts";
import { place } from "./pages/model.ts";
import { next } from "./pages/next.ts";
import { orderPage } from "./pages/order.ts";
import { ordersList, shownOrders } from "./pages/orders.ts";
import { nothing, partDetail } from "./pages/part.ts";
import { card, none } from "./pieces.ts";
import { project } from "./project.ts";
import { fillThumbs } from "./thumbs.ts";
import { basket, docked, ui } from "./ui.ts";

export function draw(): void {
  for (const k of basket) if (!project.parts.has(k)) basket.delete(k);
  if (ui.openOrder && !project.orders.has(ui.openOrder)) ui.openOrder = null;
  if (ui.page === "orders") ui.openOrder ??= (shownOrders().find((o) => o.status === "started") ?? shownOrders().find((o) => o.status === "ready") ?? shownOrders()[0])?.key ?? null;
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
  list.hidden = ui.page !== "orders";
  fill(list, list.hidden ? html`` : drawn("The list of works orders", ordersList));
}

export function drawMain(): void {
  const order = ui.openOrder && project.orders.get(ui.openOrder);
  const what = () => (ui.page === "orders" ? (order ? orderPage(order) : none("No works order is chosen.")) : { next, buying: () => html`${buyingPage()}${tickedBar()}`, bom: bomPage, commits: () => changes.page(project.state.project, card) }[ui.page]!());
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

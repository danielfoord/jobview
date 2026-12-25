// The commands of the menu bar, and the keyboard.

import { back, chooseModel, exportList, go, goTo, goToDesign, lookAtGit, openInStepView, openLog, say, select } from "./act.ts";
import * as api from "./api.ts";
import { openClaude } from "./claude.ts";
import { list, main, searchBox } from "./dom.ts";
import { draw } from "./draw.ts";
import * as edit from "./edit.ts";
import { PAGES } from "./frame.ts";
import { project } from "./project.ts";
import { openRecord } from "./record.ts";
import { checkForUpdates, setTheme, startAt } from "./session.ts";
import { current, ui } from "./ui.ts";

/** The commands of the menu bar: src-tauri/src/menu.rs. */
async function command(id: string): Promise<void> {
  if (id === "log") return openLog();
  if (document.querySelector("dialog[open]")) return;
  if (id === "new-project" || id === "open-project") return startAt(id.slice(0, -8));
  if (!project.state) return;
  const part = current();
  if (PAGES.some(([k]) => k === id)) {
    if (id !== ui.page) go({ page: id });
    if (id === "commits") void lookAtGit();
  } else if (id.startsWith("theme-")) setTheme(id.slice(6));
  else if (id === "back") back();
  else if (id === "find") {
    if (ui.page === "next" || ui.page === "commits") go({ page: "orders" });
    searchBox.select();
  } else if (id === "export") await exportList();
  else if (id === "record") openRecord();
  else if (id === "add-part") edit.openPart(null);
  else if (id === "add-order") edit.openOrder(null);
  else if (id === "changes") edit.waits() ? await edit.openWaiting() : say("No changes are put aside. “Add to a set…” in a change to the list does that.");
  else if (id === "change-order" || id === "order-parts") {
    if (ui.page !== "orders" || !ui.openOrder) say("Open a works order first.");
    else if (id === "change-order") edit.openOrder(ui.openOrder);
    else edit.openParts(ui.openOrder);
  }
  else if (id === "claude") await openClaude();
  else if (id === "updates") await checkForUpdates();
  else if (!part) say("Choose a part first.");
  else if (id === "change-part") edit.openPart(part);
  else if (id === "retire-part") edit.openRetire(part);
  else if (id === "add-model") await chooseModel(part);
  else if (id === "stepview") {
    const shown = document.querySelector<HTMLElement>(`[data-stepview="${CSS.escape(part)}"][data-n]`);
    if (shown) await openInStepView({ part, n: Number(shown.dataset.n) });
    else say("That part has no file for StepView.");
  }
}
api.onMenu(command);

/** The keys of those commands where there is no menu bar. */
const KEYS: Record<string, string> = { "1": "next", "2": "orders", "3": "buying", "4": "bom", "5": "designs", "6": "commits", "[": "back", f: "find", o: "open-project", O: "stepview", b: "record", E: "export", e: "change-part", n: "add-part", N: "add-order" };

document.addEventListener("keydown", (event) => {
  if (document.querySelector("dialog[open]") || !project.state) return;
  if ((event.metaKey || event.ctrlKey) && !api.hasMenu()) {
    const id = KEYS[event.shiftKey ? event.key.toUpperCase() : event.key];
    if (!id) return;
    event.preventDefault();
    return void command(id);
  }
  const target = event.target as HTMLElement;
  if (event.key === "Escape") {
    if (target === searchBox && ui.search) {
      ui.search = searchBox.value = "";
      return draw();
    }
    if (target.matches("input, textarea")) return target.blur();
    return ui.selected ? select(null) : undefined;
  }
  // From the search box, down goes to what it found.
  if (target === searchBox && event.key === "ArrowDown") (list.hidden ? main : list).focus();
  else if (target.matches("input:not([type=checkbox]), textarea, button, summary")) return;
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (moveTo(event.key)) event.preventDefault();
});

/** Moves through the list by keyboard. False if the key does nothing. */
function moveTo(key: string): boolean {
  if (ui.page === "next" || ui.page === "commits") return false;
  const pane = list.hidden ? main : list;
  const rows = [...pane.querySelectorAll<HTMLElement>("li[data-order], li[data-design], tr[data-part]")];
  const at = rows.findIndex((r) => r.classList.contains("on"));
  const row = rows[at];
  if (ui.page === "buying" && key === " " && row) {
    row.querySelector<HTMLInputElement>("[data-tick]")!.click();
    main.focus();
    return true;
  }
  if (ui.page === "bom" && row && (key === "ArrowRight" || key === "ArrowLeft")) {
    const twist = row.querySelector<HTMLElement>("[data-open]");
    if (twist && (twist.ariaExpanded === "true") === (key === "ArrowLeft")) twist.click();
    return true;
  }
  const last = rows.length - 1;
  const to = { ArrowDown: Math.min(at + 1, last), ArrowUp: Math.max(at - 1, 0), Home: 0, End: last }[key];
  if (to === undefined || last < 0) return false;
  const { order, design, part, spot } = rows[to]!.dataset;
  if (order) goTo(order, false);
  else if (design) goToDesign(design, false);
  else select(part!, spot);
  pane.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  return true;
}

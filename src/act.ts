// What the user can do on more than one page: change the project, and go somewhere else.

import * as api from "./api.ts";
import * as changes from "./changes.ts";
import { detail, main, message } from "./dom.ts";
import { draw, drawDetail, drawMain } from "./draw.ts";
import { today } from "./format.ts";
import { drawNav, drawStatus } from "./frame.ts";
import { partOf, project, take } from "./project.ts";
import type { Change, DesignEdit, ModelFile, ModelOf } from "./types.ts";
import { chosen, filter, open, past, ui } from "./ui.ts";
import { wayTo } from "./work.ts";

/** Reads how the project stands in git. Nobody waits for it. */
export async function lookAtGit(): Promise<void> {
  try {
    if (!(await changes.look(ui.page === "commits"))) return;
    drawNav();
    if (ui.page === "commits" && !main.contains(document.activeElement)) drawMain();
    else drawStatus();
  } catch (e) {
    api.log(`Git can't be asked. ${e}`);
  }
}

export async function gitDo(what: "init" | "commit" | "push" | "remote"): Promise<void> {
  say("");
  const draw = () => {
    drawNav();
    drawMain();
  };
  await changes.act(what, draw).then((text) => text && say(text), (e) => say(String(e), true));
}

export function say(text: string, bad = false): void {
  message.textContent = text;
  message.classList.toggle("bad", bad);
  message.hidden = !text;
}

/** False if it was refused. */
export async function apply(change: Change, redraw = true): Promise<boolean> {
  say("");
  try {
    take(await api.change(change));
    void lookAtGit();
  } catch (e) {
    say(String(e), true);
    if (redraw) draw();
    return false;
  }
  if (redraw) {
    // Drawing again would lose the place of someone using the keyboard.
    const at = document.activeElement as HTMLElement | null;
    const { step, of } = at?.dataset ?? {};
    draw();
    if (step) main.querySelector<HTMLElement>(`[data-step="${step}"][data-of="${of}"]`)?.focus();
  }
  return true;
}

export function select(key: string | null, where: string | null = null): void {
  [ui.selected, ui.spot, ui.removing] = [key, where, null];
  drawMain();
  drawDetail();
  detail.scrollTop = 0;
}

/** Shows another page or order. Back returns to this one. */
export function go(to: { page?: string; openOrder?: string | null; openDesign?: string | null; selected?: string | null }, remember = true): void {
  if (remember) past.push({ page: ui.page, openOrder: ui.openOrder, openDesign: ui.openDesign, selected: ui.selected });
  if (to.page && to.page !== ui.page) ui.search = "";
  ui.page = to.page ?? ui.page;
  ui.openOrder = to.openOrder === undefined ? ui.openOrder : to.openOrder;
  ui.openDesign = to.openDesign === undefined ? ui.openDesign : to.openDesign;
  [ui.selected, ui.spot, ui.removing] = [to.selected ?? null, null, null];
  draw();
  if (remember) [main, ...main.querySelectorAll(".col")].forEach((e) => (e.scrollTop = 0));
  document.querySelector("#list .on, #main tr.on")?.scrollIntoView({ block: "nearest" });
}

export const goTo = (order: string, remember = true) => go({ page: "orders", openOrder: order }, remember);

export const goToDesign = (part: string, remember = true) => go({ page: "designs", openDesign: part }, remember);

/** Changes the design that is showing. */
export const design = (change: DesignEdit) => apply({ do: "design", part: ui.openDesign!, changes: [change] });

/** Shows a part in the list that it is in: what is made in the bill of materials, folded out as far as it, and the rest in Buying. */
export function showPart(key: string): void {
  ui.search = "";
  if (partOf(key).made) wayTo(project.state.lines, [project.state.root, ...project.state.parts.filter((i) => i.trial).map((i) => i.key)], key).forEach((at) => open.add(at));
  else filter.buying = "all";
  go({ page: partOf(key).made ? "bom" : "buying", selected: key });
}

export function back(): void {
  const to = past.pop();
  if (to) go(to, false);
}

export async function addModel(part: string, path: string | null): Promise<void> {
  if (!path) return;
  const was = partOf(part).models;
  if (!(await apply({ do: "add_model", part, path }, false))) return;
  showNew(part, was, "Added");
}

/** Shows the model that a part has now and hadn't before, and says whether it is a copy. */
export function showNew(part: string, was: ModelFile[], done: string): void {
  const now = partOf(part).models;
  const n = now.findIndex((m) => !was.some((w) => w.id === m.id && w.name === m.name));
  if (n < 0) chosen.delete(part);
  else chosen.set(part, n);
  draw();
  say(n < 0 ? `${done}.` : now[n]!.id === null ? `${done}. It is linked, so it always shows the design's file.` : `${done}. The project has its own copy.`);
}

export async function exportList(): Promise<void> {
  if (["next", "designs", "commits"].includes(ui.page)) return say("Open the list that you want to save.");
  try {
    if (await api.exportList(ui.page, `${project.state.name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-")}-${ui.page}-${today()}.csv`)) say("Saved.");
  } catch (e) {
    say(String(e), true);
  }
}

export async function openInStepView(of: ModelOf): Promise<void> {
  say("");
  await api.showInStepView(of).catch((e) => say(String(e), true));
}

export async function openInBoardView(of: Parameters<typeof api.showInBoardView>[0]): Promise<void> {
  say("");
  await api.showInBoardView(of).catch((e) => say(String(e), true));
}

export async function openInBambuStudio(of: Parameters<typeof api.showInBambuStudio>[0]): Promise<void> {
  say("");
  await api.showInBambuStudio(of).catch((e) => say(String(e), true));
}

export const chooseModel = async (part: string) => addModel(part, await api.pickModel(`A model of ${partOf(part).name}`));

export const openLog = () => api.showLog().catch((e) => say(String(e)));

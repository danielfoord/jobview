import * as api from "./api.ts";
import { type Fields, changedOrder, changedPart, newOrder, newPart, orderParts, retirement, writeFits } from "./edits.ts";
import { Html, type Value, html, money, orderNumber, plural } from "./format.ts";
import type { Edit, Order, State } from "./types.ts";
import { KIND } from "./work.ts";

// The dialogs that change the list: parts, what each works order takes, and the works orders. What a change would do is
// asked of the store while the user writes, so the rules and the words are the same as for Claude Code.

const box = document.getElementById("edit") as HTMLDialogElement;

/** Changes put aside to be made together, and what each does. */
let waiting: { edits: Edit[]; says: string[] }[] = [];
/** The list as it would be with those made. */
let draft: State | null = null;
/** What the form asks for now. Null in the dialog of the changes that wait. */
let read: (() => Edit[]) | null = null;
/** Counts the looks, so that a slow answer doesn't replace a newer one. */
let looks = 0;
let timer = 0;

let host: { state: () => State; take: (s: State, says: string) => void; changed: () => void };
export function start(h: typeof host): void {
  host = h;
}

export const isOpen = () => box.open;
export const waits = () => waiting.reduce((n, w) => n + w.edits.length, 0);
box.addEventListener("close", () => host.changed());

const list = () => draft ?? host.state();
const orderName = (o: Order) => `${orderNumber(o.number)} ${o.name}`;
const orderCalled = (key: string | null) => list().orders.filter((o) => o.key === key).map(orderName)[0] ?? "";
const partCalled = (key: string) => list().parts.find((i) => i.key === key)?.name ?? key;
const isOpenOrder = (o: Order) => o.status === "waiting" || o.status === "ready";

// ------------------------------------------------------------------ pieces of the forms

const field = (label: string, name: string, value: Value = "", more: Value = "") => html`<label>${label} <input name="${name}" value="${value}" ${more} /></label>`;
const wide = (label: string, name: string, value: Value = "", more: Value = "") => html`<label class="wide">${label} <input name="${name}" value="${value}" ${more} /></label>`;
const options = (id: string, of: string[]) => html`<datalist id="${id}">${of.map((v) => html`<option value="${v}"></option>`)}</datalist>`;
const orderOptions = (open = false) => options("edit-orders", list().orders.filter((o) => !open || isOpenOrder(o)).map(orderName));
const partOptions = () => options("edit-parts", list().parts.filter((i) => !i.retired).map((i) => i.name));
const stages = (now: string) => html`<label>Stage <select name="stage">${list().stages.map((s) => html`<option ${s === now && html`selected`}>${s}</option>`)}</select></label>`;

/** Sawing, for one, is none of them. */
const kinds = (now: string | null | undefined) => html`<label>Kind <select name="kind"><option value="">None of these</option>${Object.entries(KIND).map(([k, name]) => html`<option value="${k}" ${k === now && html`selected`}>${name}</option>`)}</select></label>`;

/** Lines of a list. There is always an empty one at the end. */
const rows = (kind: string, title: string, heads: string[], of: Html[]) =>
  html`<fieldset class="wide"><legend>${title}</legend>${heads.length > 1 && html`<div class="edit-row muted">${heads.map((h) => html`<span>${h}</span>`)}</div>`}${of.map((r) => html`<div class="edit-row" data-row="${kind}">${r}</div>`)}<template>${of.at(-1)}</template></fieldset>`;

const partRow = (part = "", quantity: number | string = "", used = true) => html`<input name="row-part" list="edit-parts" value="${part}" placeholder="Add a part" aria-label="Part" />
  <input name="row-quantity" inputmode="decimal" value="${quantity}" aria-label="Quantity" /><label class="check"><input name="row-used" type="checkbox" ${used && html`checked`} /> Used up</label>`;
const afterRow = (order = "") => html`<input name="row-after" list="edit-orders" value="${order}" placeholder="Add a works order" aria-label="Works order it waits for" />`;
const useRow = () => html`<input name="row-order" list="edit-orders" placeholder="Add a works order" aria-label="Works order" /><input name="row-quantity" inputmode="decimal" aria-label="Quantity" />`;
const partRows = (o?: Order) =>
  rows("part", o ? "" : "Parts it takes", ["Part", "Quantity", ""], [...Object.entries(o?.parts ?? {}).map(([k, q]) => partRow(partCalled(k), q)), ...Object.entries(o?.needs ?? {}).map(([k, q]) => partRow(partCalled(k), q, false)), partRow()]);

const readRows = <T>(kind: string, as: (value: (name: string) => HTMLInputElement) => T): T[] =>
  [...box.querySelectorAll<HTMLElement>(`[data-row="${kind}"]`)].map((row) => as((name) => row.querySelector<HTMLInputElement>(`[name="row-${name}"]`)!));
const readParts = () => readRows("part", (f) => ({ part: f("part").value, quantity: f("quantity").value, used: f("used").checked }));
const readAfter = () => readRows("after", (f) => f("after").value);
const fields = () => Object.fromEntries(new FormData(box.querySelector("form")!)) as Fields;

// ------------------------------------------------------------------ the dialog

function show(title: string, body: Html, reads: () => Edit[]): void {
  read = reads;
  const n = waits();
  box.innerHTML = html`<form autocomplete="off"><h2 id="edit-title">${title}</h2>
    ${n > 0 && html`<p class="muted">On top of the ${plural(n, "change")} that ${n === 1 ? "waits" : "wait"} already.</p>`}
    <div class="edit-body">${body}</div><div id="edit-says" role="status"></div>
    <div class="actions"><button type="button" data-edit="close">Cancel</button>${
      n > 0
        ? html`<button class="primary" data-submit>Add to the set</button>`
        : html`<button type="button" data-edit="collect" data-submit title="Put it aside, to make several changes at once">Add to a set…</button><button class="primary" data-submit>Save</button>`
    }</div></form>`.text;
  if (!box.open) box.showModal();
  void look();
}

/** What the changes come to: in words, in money, and what to think about. */
function outcome(says: string[], doubts: string[], after: State): Html {
  const [was, now] = [host.state().money, after.money];
  const cost = (m: State["money"]) => `${money(m.to_spend)}${m.unpriced ? ` + ${m.unpriced} without a price` : ""}${m.foreign ? ` + ${m.foreign} not priced in pounds` : ""}`;
  return html`<ul class="note">${says.map((s) => html`<li>${s}.</li>`)}${cost(was) !== cost(now) && html`<li>Still to buy, at least: ${cost(now)}, was ${cost(was)}.</li>`}</ul>${doubts.length > 0 && html`<ul class="note warn">${doubts.map((d) => html`<li>${d}</li>`)}</ul>`}`;
}

function tell(what: Html | null, ready: boolean): void {
  const says = box.querySelector("#edit-says");
  if (says) says.innerHTML = what?.text ?? "";
  for (const b of box.querySelectorAll<HTMLButtonElement>("[data-submit]")) b.disabled = !ready;
}

const problem = (e: unknown) => html`<p class="note warn">${String(e)}</p>`;
const aside = () => waiting.flatMap((w) => w.edits);

/** Asks what the form would do, without doing it. */
async function look(): Promise<void> {
  const mine = ++looks;
  try {
    const edits = read!();
    if (!edits.length) return tell(null, false);
    const found = await api.preview([...aside(), ...edits]);
    if (mine === looks && box.open) tell(outcome(found.says.slice(waits()), found.doubts, found.state), true);
  } catch (e) {
    if (mine === looks) tell(problem(e), false);
  }
}

box.addEventListener("input", (event) => {
  const row = (event.target as HTMLElement).closest<HTMLElement>("[data-row]");
  // The last line is in use now, so there has to be another.
  if (row && !row.nextElementSibling?.matches("[data-row]") && row.querySelector("input")!.value) {
    const next = row.cloneNode() as HTMLElement;
    next.innerHTML = row.parentElement!.querySelector("template")!.innerHTML;
    row.after(next);
  }
  clearTimeout(timer);
  timer = window.setTimeout(look, 250);
});

box.addEventListener("submit", (event) => {
  event.preventDefault();
  event.stopPropagation();
  void (read && waits() ? collect() : make());
});

box.addEventListener("click", async (event) => {
  const at = (event.target as Element).closest<HTMLElement>("[data-edit]");
  if (!at) return;
  event.stopPropagation();
  const todo = at.dataset.edit!;
  if (todo === "close") box.close();
  else if (todo === "collect") await collect();
  else if (todo === "discard") {
    [waiting, draft] = [[], null];
    box.close();
  } else if (todo === "drop") {
    waiting.splice(Number(at.dataset.n), 1);
    if (waiting.length) await openWaiting();
    else {
      draft = null;
      box.close();
    }
  }
});

/** Makes what the form asks for, or else all that waits. All of it or nothing. */
async function make(): Promise<void> {
  clearTimeout(timer);
  looks++;
  try {
    const edits = read ? read() : aside();
    if (!edits.length) return;
    tell(null, false);
    const state = await api.change({ do: "edit", edits });
    if (!read) [waiting, draft] = [[], null];
    box.close();
    host.take(state, edits.length === 1 ? "Saved." : `${plural(edits.length, "change")} made.`);
  } catch (e) {
    tell(problem(e), true);
  }
}

/** Puts what the form asks for aside, to be made together with others. */
async function collect(): Promise<void> {
  clearTimeout(timer);
  looks++;
  try {
    const edits = read!();
    if (!edits.length) return;
    const found = await api.preview([...aside(), ...edits]);
    waiting.push({ edits, says: found.says.slice(waits()) });
    draft = found.state;
    box.close();
  } catch (e) {
    tell(problem(e), false);
  }
}

/** The changes that wait to be made together. */
export async function openWaiting(): Promise<void> {
  if (!waiting.length) return;
  read = null;
  const mine = ++looks;
  box.innerHTML = html`<form><h2 id="edit-title">Changes not made yet</h2><p class="muted">They are made together, or none of them if one can't be. They are gone if you quit.</p>
    <ul class="rows">${waiting.map((w, n) => html`<li><span class="grow">${w.says.map((s) => html`<div>${s}.</div>`)}</span><button type="button" class="small" data-edit="drop" data-n="${n}">Take out</button></li>`)}</ul>
    <div id="edit-says" role="status"></div>
    <div class="actions"><button type="button" data-edit="close" autofocus>Close</button><button type="button" data-edit="discard">Discard them</button><button class="primary" data-submit disabled>Make ${plural(waits(), "change")}</button></div></form>`.text;
  if (!box.open) box.showModal();
  try {
    const found = await api.preview(aside());
    draft = found.state;
    if (mine === looks) tell(outcome([], found.doubts, found.state), true);
  } catch (e) {
    draft = null;
    if (mine === looks) tell(problem(e), false);
  }
}

// ------------------------------------------------------------------ the forms

export function openPart(key: string | null): void {
  const i = key ? list().parts.find((x) => x.key === key) : undefined;
  if (key && !i) return;
  const { parts } = list();
  const kinds = [...new Set(parts.filter((x) => !x.made).map((x) => x.category))].sort();
  const gate = orderCalled(i?.do_not_order_before ?? null);
  const bought = html`${field("Part number", "mpn", i?.mpn)}${field("Unit", "unit", i?.unit, html`placeholder="pieces"`)}${field("Pack size", "pack", i?.pack ?? 1, html`inputmode="decimal"`)}${field("Material, of filament", "material", i?.material, html`list="edit-materials" placeholder="not filament"`)}`;
  show(i ? `Change ${i.name}` : "Add a part to buy", html`
    ${wide("Name", "name", i?.name, html`required`)}
    ${i?.made ? stagesAs(i.category) : html`${field("Kind", "category", i?.category, html`list="edit-kinds" required`)}${bought}`}
    ${!i?.made && field("Don't order before", "gate", gate, html`list="edit-orders" placeholder="any time"`)}
    ${!i?.made && html`<label class="check wide"><input type="checkbox" name="bare_board" ${i?.bare_board && html`checked`} /> It is a bare circuit board, without its components</label>
      <label class="wide">Fits on a circuit board, if it has no part number there: one a line, a value and a footprint <textarea name="fits" rows="2" placeholder="10k Resistor_SMD:R_0603_1608Metric">${writeFits(i?.fits)}</textarea></label>${options("edit-materials", [...new Set(["PLA", "PETG", ...parts.map((x) => x.material).filter(Boolean)])])}`}
    ${!i && html`${field("Price of a pack, £", "price", "", html`inputmode="decimal" placeholder="unknown"`)}${field("Shop", "shop")}${wide("Link", "url", "", html`placeholder="https://"`)}
      ${rows("use", "Works orders that take it", ["Works order", "Quantity"], [useRow()])}${comments}`}
    ${options("edit-kinds", kinds)}${orderOptions(!i)}`,
  () => (i ? changedPart(i, gate, fields()) : newPart(fields(), readRows("use", (f) => ({ order: f("order").value, quantity: f("quantity").value })))));
}

/** Later they are changed where they are shown. */
const comments = html`<label class="wide">Comments, in Markdown <textarea name="comments" rows="2"></textarea></label>`;

/** What is made is sorted by its stage. */
const stagesAs = (now: string) => html`<label>Stage <select name="category">${list().stages.map((s) => html`<option ${s === now && html`selected`}>${s}</option>`)}</select></label>`;

export function openRetire(key: string): void {
  const i = list().parts.find((x) => x.key === key);
  if (!i) return;
  if (i.retired) return show(`Bring back ${i.name}`, html``, () => [{ do: "bring_back_part", part: key }]);
  show(`Retire ${i.name}`, html`
    <label class="check wide"><input type="radio" name="how" value="gone" checked /> It isn't needed</label>
    <label class="check wide"><input type="radio" name="how" value="replaced" /> Another part takes its place</label>
    ${field("Replaced by", "by", "", html`list="edit-parts"`)}${field("How many for each", "each", 1, html`inputmode="decimal"`)}${partOptions()}`,
  () => retirement(i, fields()));
  box.querySelector<HTMLInputElement>('[name="by"]')!.addEventListener("input", () => (box.querySelector<HTMLInputElement>('[value="replaced"]')!.checked = true));
}

export function openParts(key: string): void {
  const o = list().orders.find((x) => x.key === key);
  if (!o) return;
  const others = o.makes ? list().orders.filter((x) => x.makes === o.makes && x.key !== key) : [];
  show(`Parts of ${orderName(o)}`, html`
    <p class="muted wide">${o.makes && o.quantity !== 1 ? `For all ${o.quantity} together. ` : ""}Empty a line to take the part out. Untick “Used up” for a tool, or a roll that does for every order.${others.length > 0 && ` ${others.map(orderName).join(", ")} ${others.length === 1 ? "makes" : "make"} the same thing and ${others.length === 1 ? "keeps its" : "keep their"} own parts.`}</p>
    ${partRows(o)}${partOptions()}`,
  () => orderParts(o, partCalled, readParts()));
}

export function openOrder(key: string | null): void {
  const o = key ? list().orders.find((x) => x.key === key) : undefined;
  if (key && !o) return;
  // What has been started keeps its place in the order of work, and what is done its steps.
  const free = !o || isOpenOrder(o);
  const after = (o?.after ?? []).map(orderCalled);
  show(o ? `Change ${orderName(o)}` : "Add a works order", html`
    ${wide("Name", "name", o?.name, html`required`)}
    ${stages(o?.stage ?? list().stages[0]!)}${kinds(o?.kind)}
    ${!o && html`${field("Makes", "makes", "", html`list="edit-made" placeholder="nothing"`)}${field("How many", "quantity", 1, html`inputmode="decimal"`)}
      <label class="check wide"><input type="checkbox" name="fresh" /> That is a new part, not on the list yet</label>${options("edit-made", list().parts.filter((i) => i.made && !i.retired).map((i) => i.name))}`}
    ${o?.makes && free && field("How many it makes", "quantity", o.quantity, html`inputmode="decimal"`)}
    ${field("File", "file", o?.file)}
    ${free && wide("Held up by", "hold", o?.hold, html`placeholder="nothing"`)}
    ${o?.status !== "done" && html`<label class="wide">Steps, one a line <textarea name="steps" rows="6">${o?.steps.map((s) => s.text).join("\n")}</textarea></label>`}
    ${free && rows("after", "Waits for", [""], [...after.map(afterRow), afterRow()])}
    ${!o && html`${partRows()}${comments}`}${orderOptions()}${partOptions()}`,
  () => (o ? changedOrder(o, after, fields(), free ? readAfter() : after) : newOrder(fields(), readAfter(), readParts())));
}

export function openRemoveOrder(key: string): void {
  const o = list().orders.find((x) => x.key === key);
  if (o) show(`Remove ${orderName(o)}`, html``, () => [{ do: "remove_order", order: key }]);
}

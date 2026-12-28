// What the user clicks, writes, ticks and drops.

import { addModel, apply, back, chooseModel, design, exportList, gitDo, go, goTo, goToDesign, lookAtGit, openInBambuStudio, openInBoardView, openInStepView, openLog, say, select, showNew } from "./act.ts";
import * as api from "./api.ts";
import * as changes from "./changes.ts";
import { openClaude } from "./claude.ts";
import { $, detail, list, main, message, tools } from "./dom.ts";
import { draw, drawDetail, drawList, drawMain, fill } from "./draw.ts";
import * as edit from "./edit.ts";
import { money, readMoney, today } from "./format.ts";
import { drawTools } from "./frame.ts";
import { fit } from "./pages/model.ts";
import { lacks } from "./pieces.ts";
import { openProblems } from "./problems.ts";
import { orderOf, partOf, project } from "./project.ts";
import { lines, openRecord, record, saveRecord, sumRecord } from "./record.ts";
import { checkForUpdates, start, startAt } from "./session.ts";
import * as begin from "./start.ts";
import type { DesignEdit, Tried } from "./types.ts";
import { basket, chosen, current, filter, open, opened, shut, ui } from "./ui.ts";

document.addEventListener("click", async (event) => {
  const target = event.target as Element;
  if (target === message) return say("");
  if (target.closest("input, .tick")) return;
  const link = target.closest<HTMLAnchorElement>("a[href]");
  if (link) {
    event.preventDefault();
    return api.openLink(link.href);
  }
  const at = target.closest<HTMLElement>("button, [data-order], [data-design], [data-part]");
  if (!at) return;
  const d = at.dataset;
  if (d.page) {
    if (d.page !== ui.page) go({ page: d.page });
    if (d.page === "commits") void lookAtGit();
  } else if (d.stage) {
    filter.orders = filter.kind = "all";
    const first = [...project.orders.values()].find((o) => o.stage === d.stage);
    if (first) goTo(first.key);
    $(`stage-${project.state.stages.indexOf(d.stage)}`).scrollIntoView();
  } else if (d.filter) {
    if (ui.page === "next") go({ page: "buying" });
    filter[ui.page] = d.filter;
    draw();
    list.scrollTop = main.scrollTop = 0;
    tools.querySelector<HTMLElement>(`[data-filter="${d.filter}"]`)?.focus();
  } else if (d.by) {
    ui.byShop = d.by === "shop";
    draw();
    tools.querySelector<HTMLElement>(`[data-by="${d.by}"]`)?.focus();
  } else if (d.open) {
    const set = ui.search ? shut : open;
    if (!set.delete(d.open)) set.add(d.open);
    drawMain();
  } else if (d.url) {
    api.openLink(d.url);
  } else if ("export" in d) {
    await exportList();
  } else if ("back" in d) {
    back();
  } else if ("close" in d) {
    select(null);
  } else if (d.do) {
    await apply({ do: d.do as "start" | "finish" | "reopen", order: ui.openOrder! });
  } else if (d.source) {
    ui.editing = { part: ui.selected!, source: d.source === "new" ? "new" : Number(d.source) };
    drawDetail();
    detail.querySelector<HTMLInputElement>('#source [name="shop"]')?.focus();
  } else if (d.prefer) {
    ui.editing = null;
    await apply({ do: "prefer_source", part: ui.selected!, id: Number(d.prefer) });
  } else if (d.removeSource) {
    ui.editing = null;
    if (await apply({ do: "remove_source", part: ui.selected!, id: Number(d.removeSource) })) say("Source removed.");
  } else if ("searched" in d) {
    ui.searching = d.searched || null;
    drawDetail();
    detail.querySelector<HTMLInputElement>('#searched [name="note"]')?.focus();
  } else if ("searchAgain" in d) {
    await apply({ do: "searched", part: ui.selected!, note: null });
  } else if (d.arrive) {
    await apply({ do: "arrive", ids: d.arrive.split(" ").map(Number), date: today() });
  } else if (d.unbuy) {
    await apply({ do: "unbuy", id: Number(d.unbuy) });
  } else if (d.tickOrder) {
    basket.clear();
    for (const { i } of lacks(orderOf(d.tickOrder)).now) basket.add(i.key);
    filter.buying = "ticked";
    go({ page: "buying" });
  } else if (d.tickParts) {
    basket.clear();
    for (const k of d.tickParts.split("\n")) basket.add(k);
    filter.buying = "ticked";
    go({ page: "buying" });
  } else if ("untick" in d) {
    basket.clear();
    if (filter.buying === "ticked") filter.buying = "buy";
    draw();
    main.focus();
  } else if ("record" in d) {
    openRecord();
  } else if ("cancel" in d) {
    record.close();
  } else if ("fill" in d) {
    for (const l of lines()) {
      const { price } = partOf(l.part);
      if (price !== null && !l.paid.value) l.paid.value = (price * Number(l.packs.value)).toFixed(2);
    }
    sumRecord();
  } else if ("updates" in d) {
    await checkForUpdates();
  } else if ("claude" in d) {
    await openClaude();
  } else if (d.start) {
    await startAt(d.start);
  } else if (d.recent) {
    await begin.reopen(d.recent).catch(async (e) => fill(main, begin.screen(await api.start(), String(e))));
  } else if ("forget" in d) {
    await api.forgetProjects();
    fill(main, begin.screen(await api.start()));
  } else if (d.git) {
    await gitDo(d.git as "init" | "push");
  } else if (d.comments) {
    if (d.comments === "cancel") ui.commenting = null;
    else {
      const of = JSON.parse(d.comments) as { order: string } | { part: string };
      const { comments } = "order" in of ? orderOf(of.order) : partOf(of.part);
      ui.commenting = { of, was: comments, text: comments };
    }
    drawMain();
    drawDetail();
    document.querySelector<HTMLElement>("#comments textarea")?.focus();
  } else if (d.startDesign) {
    if (await apply({ do: "start_design", part: d.startDesign }, false)) goToDesign(d.startDesign);
  } else if (d.choose) {
    write({ key: d.choose, chosen: d.option!, text: "", source: "" });
  } else if ("requirement" in d) {
    const r = project.designs.get(ui.openDesign!)!.requirements.find((r) => r.key === d.requirement);
    // Whoever writes a new one here is where it comes from.
    write({ key: r?.key ?? "", chosen: "", text: r?.text ?? "", source: r ? r.source : THE_USER });
  } else if ("leave" in d) {
    ui.designing = null;
    say("");
    drawMain();
  } else if (d.accept) {
    if (await design({ do: "change_requirement", requirement: d.accept, source: THE_USER })) say(`${d.accept} accepted.`);
  } else if (d.openAgain) {
    if (await design({ do: "reopen", decision: d.openAgain })) say(`${d.openAgain} is open again.`);
  } else if (d.approve) {
    if (await apply({ do: "review", part: ui.openDesign!, revision: Number(d.approve), approved: true, comment: "" })) say(`Revision ${d.approve} approved.`);
  } else if (d.sendBack) {
    write({ key: d.sendBack, chosen: "", text: "", source: "" });
  } else if (d.tried) {
    write({ key: "trial", chosen: d.tried, text: "", source: "", measured: {} });
  } else if (d.look) {
    ui.looking = d.look;
    drawMain();
  } else if ("problems" in d) {
    openProblems();
  } else if ("log" in d) {
    await openLog();
  } else if ("reload" in d) {
    await start();
  } else if (d.model) {
    [ui.removing] = [null, chosen.set(d.model, Number(d.n))];
    drawMain();
    drawDetail();
  } else if (d.stepview) {
    await openInStepView(d.revision ? { part: d.stepview, revision: Number(d.revision), file: d.file! } : { part: d.stepview, n: Number(d.n) });
  } else if (d.boardview) {
    await openInBoardView({ part: d.boardview, n: Number(d.n) });
  } else if (d.boardOf) {
    await openInBoardView({ order: d.boardOf });
  } else if (d.print) {
    await openInBambuStudio(d.revision ? { part: d.print, revision: Number(d.revision), file: d.file! } : { part: d.print, n: Number(d.n) });
  } else if (d.printOf) {
    await openInBambuStudio({ order: d.printOf });
  } else if ("fit" in d) {
    fit(at.closest<HTMLElement>("#main, #detail")!);
  } else if (d.editPart !== undefined) {
    edit.openPart(d.editPart || null);
  } else if (d.retire) {
    edit.openRetire(d.retire);
  } else if (d.editOrder !== undefined) {
    edit.openOrder(d.editOrder || null);
  } else if (d.editParts) {
    edit.openParts(d.editParts);
  } else if (d.removeOrder) {
    edit.openRemoveOrder(d.removeOrder);
  } else if ("waiting" in d) {
    await edit.openWaiting();
  } else if (d.replaceModel) {
    const was = project.parts.get(d.replaceModel)!.models;
    const { id, name } = was[Number(d.n)]!;
    const path = await api.pickModel(`Another model in place of ${name}`);
    if (path && await apply({ do: "edit", edits: [{ do: "replace_model", part: d.replaceModel, model: id ?? name, path }] })) {
      showNew(d.replaceModel, was, "Replaced");
    }
  } else if (d.addModel) {
    await chooseModel(d.addModel);
  } else if (d.removeModel) {
    const { id, name } = project.parts.get(d.removeModel)!.models[Number(d.n)]!;
    const which = `${d.removeModel}\n${id ?? name}`;
    if (ui.removing === which) {
      chosen.delete(d.removeModel);
      ui.removing = null;
      await apply({ do: "edit", edits: [{ do: "remove_model", part: d.removeModel, model: id ?? name }] });
    } else {
      ui.removing = which;
      drawMain();
      drawDetail();
    }
  } else {
    const row = at.closest<HTMLElement>("[data-order], [data-design], [data-part]");
    if (row?.dataset.design) return ui.page === "designs" && row.dataset.design === ui.openDesign ? undefined : goToDesign(row.dataset.design);
    if (row?.dataset.order && row.dataset.order !== ui.openOrder) goTo(row.dataset.order);
    else if (row?.dataset.order) go({ page: "orders" }, ui.page !== "orders");
    else if (row?.dataset.part) select(row.dataset.part, row.dataset.spot);
  }
});

/** What is left out stays as it is, whoever changed it meanwhile. */
const changed = (now: string, was = "") => (now.trim() === was ? undefined : now);

/** The source of what is said in the window, as Claude Code writes it too. */
const THE_USER = "the user";

/** Opens the form in the design that is showing. */
function write(what: Omit<NonNullable<typeof ui.designing>, "part">): void {
  ui.designing = { part: ui.openDesign!, ...what };
  drawMain();
  main.querySelector<HTMLElement>("#settle textarea, #requirement textarea, #send-back textarea, #trial input, #trial textarea")?.focus();
}

document.addEventListener("toggle", (event) => {
  const at = event.target as HTMLDetailsElement;
  const key = at.dataset?.details;
  if (key) opened[at.open ? "add" : "delete"](key);
}, true);

// A model file dropped on the window goes to the part that is showing.
api.onDrop(async (paths) => {
  const part = current();
  if (!part) return say("Choose a part first, then drop its model file.", true);
  for (const path of paths) await addModel(part, path);
});

document.addEventListener("input", (event) => {
  const at = event.target as HTMLInputElement;
  if (record.contains(at)) return sumRecord();
  if (at.closest("dialog")) return;
  if (at.closest("#commit, #remote")) return changes.write(at.name, at.value);
  if (at.name === "comments" && ui.commenting) ui.commenting.text = at.value;
  if (at.closest("#settle, #requirement, #send-back") && ui.designing) ui.designing[at.name as "text" | "source"] = at.value;
  if (at.closest("#trial") && ui.designing) {
    if (at.name === "text") ui.designing.text = at.value;
    else ui.designing.measured![at.name] = at.value;
  }
  if (at.id !== "search") return;
  ui.search = at.value;
  shut.clear();
  drawList();
  drawMain();
});

document.addEventListener("change", async (event) => {
  const at = event.target as HTMLInputElement;
  if (at.dataset.price) {
    const price = readMoney(at.value);
    const i = partOf(at.dataset.price);
    if (Number.isNaN(price)) return say("Write the amount like 12.50.", true);
    // Not drawn again: the row would go, and with it the place of someone filling in several.
    if (price === null && !i.sources.length) return;
    if (await apply({ do: "price", part: i.key, price, shop: i.shop, url: i.url }, false)) say(price === null ? "Price removed." : `${i.name}: ${money(price)}.`);
  } else if (at.dataset.tick || at.dataset.tickAll) {
    for (const k of (at.dataset.tick ?? at.dataset.tickAll!).split("\n")) basket[at.checked ? "add" : "delete"](k);
    if (!basket.size && filter.buying === "ticked") filter.buying = "buy";
    drawTools();
    drawMain();
    main.querySelector<HTMLElement>(at.dataset.tick ? `[data-tick="${CSS.escape(at.dataset.tick)}"]` : `[data-tick-all="${CSS.escape(at.dataset.tickAll!)}"]`)?.focus();
  } else if ("kind" in at.dataset) {
    filter.kind = at.value;
    draw();
    list.scrollTop = 0;
    tools.querySelector<HTMLElement>("[data-kind]")?.focus();
  } else if (at.dataset.step) {
    const o = orderOf(at.dataset.of!);
    await apply({ do: "step", order: o.key, step: o.steps[Number(at.dataset.step)]!.text, done: at.checked });
  }
});

document.addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.target as HTMLFormElement;
  if (form.id === "record-form") return saveRecord(form);
  if (form.id === "commit" || form.id === "remote") return gitDo(form.id);
  if (form.id === "comments" && ui.commenting) {
    const { of, was, text } = ui.commenting;
    // What was written stays there if it can't be saved.
    if (text.trim() !== was && !(await apply({ do: "edit", edits: [{ do: "set_comments", ...of, text, was }] }, false))) return;
    ui.commenting = null;
    return draw();
  }
  if (form.id === "send-back" && ui.designing) {
    const { part, key, text } = ui.designing;
    if (!(await apply({ do: "review", part, revision: Number(key), approved: false, comment: text }, false))) return;
    ui.designing = null;
    draw();
    return say(`Revision ${key} sent back.`);
  }
  if (form.id === "trial" && ui.designing) {
    const { part, chosen, text, measured } = ui.designing;
    const outcome = chosen as Tried;
    // What was accepted meanwhile needs no measuring.
    const open = outcome === "passed" ? project.designs.get(part)!.assumptions : [];
    if (!(await apply({ do: "design", part, changes: [{ do: "record_trial", outcome, says: text, measured: open.map((key) => ({ key, found: measured?.[key] ?? "" })) }] }, false))) return;
    ui.designing = null;
    draw();
    return say(outcome === "failed" ? "Noted. The design needs a new revision." : "Released: its files are the part's design files now.");
  }
  if ((form.id === "settle" || form.id === "requirement") && ui.designing) {
    const { part, key, chosen, text, source } = ui.designing;
    const was = project.designs.get(part)?.requirements.find((r) => r.key === key);
    const change: DesignEdit = form.id === "settle" ? { do: "decide", decision: key, chosen, why: text } : key ? { do: "change_requirement", requirement: key, text: changed(text, was?.text), source: changed(source, was?.source) } : { do: "add_requirement", text, source };
    const same = was && text.trim() === was.text && source.trim() === was.source;
    // What was written stays there if it can't be saved.
    if (!same && !(await apply({ do: "design", part, changes: [change] }, false))) return;
    ui.designing = null;
    draw();
    return same ? undefined : say(form.id === "settle" ? `${key} settled: ${chosen}.` : "Requirement saved.");
  }
  const text = (name: string) => String(new FormData(form).get(name) ?? "").trim();
  const part = ui.selected!;
  if (form.id === "source") {
    const currency = text("currency");
    const price = readMoney(text("price"), currency);
    if (Number.isNaN(price)) return say("Write the amount like 12.50.", true);
    const id = form.dataset.id ? Number(form.dataset.id) : null;
    const was = project.parts.get(part)!.sources.map((s) => s.id);
    if (!(await apply({ do: "source", part, id, quote: { shop: text("shop"), url: text("url"), price, currency } }, false))) return;
    // The one just saved stays in the form: the one that wasn't there before.
    const now = project.parts.get(part)!.sources;
    const saved = now.find((s) => !was.includes(s.id)) ?? now.find((s) => s.id === id);
    ui.editing = saved ? { part, source: saved.id } : null;
    draw();
    say(id === null ? "Source added." : "Source saved.");
  } else if (form.id === "searched") {
    ui.searching = null;
    if (await apply({ do: "searched", part, note: text("note") })) say("Noted, with today's date.");
  } else if (form.id === "buy") {
    const pounds = readMoney(text("paid"));
    if (Number.isNaN(pounds)) return say("Write the amount like 12.50.", true);
    const arrived = text("arrived") === "on";
    if (await apply({ do: "buy", lines: [{ part, packs: Number(text("packs")), paid: pounds, shop: partOf(part).shop }], date: text("date"), arrived })) say("Purchase recorded.");
  }
});

// An app has no page to reload or go back from.
document.addEventListener("contextmenu", (event) => {
  if (!(event.target as Element).matches("input, textarea")) event.preventDefault();
});

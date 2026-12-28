// The 3D view of a part, and the files it can show.

import * as api from "../api.ts";
import { Html, html } from "../format.ts";
import { printButton } from "../pieces.ts";
import { partOf } from "../project.ts";
import { after } from "../thumbs.ts";
import type { ModelOf, Part } from "../types.ts";
import { chosen, ui } from "../ui.ts";
import { Viewer } from "../viewer.ts";

/** The 3D view of a part, and the files it can show. `prints`: whether it can be printed from here. */
export function modelCard(i: Part, prints = true): Html {
  const n = Math.min(chosen.get(i.key) ?? Math.max(i.models.findIndex((m) => m.path), 0), i.models.length - 1);
  const m = i.models[n];
  const add = html`<button class="small" data-add-model="${i.key}">Add a file…</button>`;
  if (!m) return html`<div class="card"><div class="model-bar">${add}<span class="muted">STEP, STL, OBJ or 3MF. Or drop it here.</span></div></div>`;
  // Also beside the STEP file, unless it isn't clear which print file is meant.
  const files = prints ? i.models.flatMap((x, at) => (x.print && x.path ? [at] : [])) : [];
  const print = files.includes(n) ? n : files.length === 1 ? files[0]! : -1;
  const base = (name: string) => name.split("/").pop()!;
  const label = (x: typeof m) => (x.parts.length ? `In ${base(x.name)}` : base(x.name));
  return html`<div class="card">
    <div class="view" ${m.path && !m.flat && html`data-view="${i.key}" data-n="${n}"`}>${!m.path ? html`<p>${m.name} isn't there.</p>` : m.flat && html`<p>${base(m.name)} is a KiCad file. BoardView shows it.</p>`}</div>
    <div class="model-bar">
      ${i.models.length > 1 && html`<div class="group" role="group" aria-label="Model file">${i.models.map((x, at) => html`<button class="small" data-model="${i.key}" data-n="${at}" aria-pressed="${String(at === n)}" title="${x.name}">${label(x)}</button>`)}</div>`}
      ${m.path && !m.flat && html`<button class="small" data-stepview="${i.key}" data-n="${n}" title="${m.name}"><svg aria-hidden="true"><use href="#stepview"/></svg>Open in StepView</button>`}
      ${m.board && html`<button class="small" data-boardview="${i.key}" data-n="${n}" title="${m.board}"><svg aria-hidden="true"><use href="#boardview"/></svg>Open in BoardView</button>`}
      ${print >= 0 && printButton(html`data-print="${i.key}" data-n="${print}"`, i.models[print]!.name, "small")}
      ${m.path && !m.flat && html`<button class="small" data-fit>Fit</button>`}
      ${add}<button class="small" data-replace-model="${i.key}" data-n="${n}">Replace…</button><button class="small" data-remove-model="${i.key}" data-n="${n}">${ui.removing === `${i.key}\n${m.id ?? m.name}` ? "Really remove it?" : "Remove"}</button>
    </div></div>`;
}

/** The 3D views of a page, by its element and their place in it. Drawing the page again keeps them, turned as they were. */
export const views = new Map<string, { viewer: Viewer; shows: string }>();
const viewsIn = (where: HTMLElement) => [...where.querySelectorAll(".view .viewer")].flatMap((el) => [...views.values()].filter((v) => v.viewer.el === el));
export const fit = (where: HTMLElement) => viewsIn(where)[0]?.viewer.fit();

/** What a view asks for: `key` is another once its file has changed. */
function asked({ dataset: d }: HTMLElement): { of: ModelOf; key: string; parts: string[] } {
  if (d.revision) return { of: { part: d.view!, revision: Number(d.revision), file: d.file! }, key: d.digest!, parts: [] };
  const m = partOf(d.view!).models[Number(d.n)]!;
  return { of: { part: d.view!, n: Number(d.n) }, key: `${m.path}\n${m.version}`, parts: m.parts };
}

export function place(where: HTMLElement): void {
  const slots = [...where.querySelectorAll<HTMLElement>("[data-view]")];
  slots.forEach((slot, at) => fillView(where, slot, at));
  Viewer.together(slots.length > 1 ? viewsIn(where).map((v) => v.viewer) : []);
}

function fillView(where: HTMLElement, slot: HTMLElement, place: number): void {
  const { of, key, parts } = asked(slot);
  const id = `${where.id} ${place}`;
  let view = views.get(id);
  if (!view) views.set(id, (view = { viewer: new Viewer(), shows: "" }));
  const { viewer } = view;
  slot.prepend(viewer.el);
  const shows = [key, ...parts].join("\n");
  if (view.shows === shows) return;
  view.shows = shows;
  viewer.clear();
  const tell = (text: string) => {
    const at = where.querySelectorAll("[data-view]")[place];
    if (view.shows !== shows || !at) return;
    at.querySelector("p")?.remove();
    if (text) at.append(Object.assign(document.createElement("p"), { textContent: text }));
  };
  tell("Loading…");
  // Not for each part that the arrow keys pass by.
  const loading = new Promise((r) => setTimeout(r, 120)).then(() => (view.shows === shows ? api.model(of, key) : Promise.reject("")));
  after(loading);
  loading.then(
    (model) => {
      if (view.shows !== shows) return; // another one was chosen meanwhile
      viewer.show(model, parts, "ghost");
      tell("");
    },
    (e) => {
      if (view.shows !== shows) return;
      tell(String(e));
      view.shows = "";
    },
  );
}

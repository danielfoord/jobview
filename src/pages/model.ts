// The 3D view of a part, and the files it can show.

import * as api from "../api.ts";
import { Html, html } from "../format.ts";
import { partOf } from "../project.ts";
import { after } from "../thumbs.ts";
import type { Part } from "../types.ts";
import { chosen, ui } from "../ui.ts";
import { Viewer } from "../viewer.ts";

/** The 3D view of a part, and the files it can show. */
export function modelCard(i: Part): Html {
  const n = Math.min(chosen.get(i.key) ?? Math.max(i.models.findIndex((m) => m.path), 0), i.models.length - 1);
  const m = i.models[n];
  const add = html`<button class="small" data-add-model="${i.key}">Add a file…</button>`;
  if (!m) return html`<div class="card"><div class="model-bar">${add}<span class="muted">STEP, STL, OBJ or 3MF. Or drop it here.</span></div></div>`;
  const base = (name: string) => name.split("/").pop()!;
  const label = (x: typeof m) => (x.parts.length ? `In ${base(x.name)}` : base(x.name));
  return html`<div class="card">
    <div class="view" ${m.path && !m.flat && html`data-view="${i.key}" data-n="${n}"`}>${!m.path ? html`<p>${m.name} isn't there.</p>` : m.flat && html`<p>${base(m.name)} is a KiCad file. BoardView shows it.</p>`}</div>
    <div class="model-bar">
      ${i.models.length > 1 && html`<div class="group" role="group" aria-label="Model file">${i.models.map((x, at) => html`<button class="small" data-model="${i.key}" data-n="${at}" aria-pressed="${String(at === n)}" title="${x.name}">${label(x)}</button>`)}</div>`}
      ${m.path && !m.flat && html`<button class="small" data-stepview="${i.key}" data-n="${n}" title="${m.name}"><svg aria-hidden="true"><use href="#stepview"/></svg>Open in StepView</button>`}
      ${m.board && html`<button class="small" data-boardview="${i.key}" data-n="${n}" title="${m.board}"><svg aria-hidden="true"><use href="#boardview"/></svg>Open in BoardView</button>`}
      ${m.path && !m.flat && html`<button class="small" data-fit>Fit</button>`}
      ${add}<button class="small" data-replace-model="${i.key}" data-n="${n}">Replace…</button><button class="small" data-remove-model="${i.key}" data-n="${n}">${ui.removing === `${i.key}\n${m.id ?? m.name}` ? "Really remove it?" : "Remove"}</button>
    </div></div>`;
}

/** The 3D view of the page and that of the side panel. Drawing the page again keeps them, turned as they were. */
export const views = new Map<HTMLElement, { viewer: Viewer; shows: string }>();

export function place(where: HTMLElement): void {
  const slot = where.querySelector<HTMLElement>("[data-view]");
  if (!slot) return;
  const [part, n] = [slot.dataset.view!, Number(slot.dataset.n)];
  const m = partOf(part).models[n]!;
  let view = views.get(where);
  if (!view) views.set(where, (view = { viewer: new Viewer(), shows: "" }));
  const { viewer } = view;
  slot.prepend(viewer.el);
  const shows = [m.path, m.version, ...m.parts].join("\n");
  if (view.shows === shows) return;
  view.shows = shows;
  viewer.clear();
  const tell = (text: string) => {
    const at = where.querySelector("[data-view]");
    if (view.shows !== shows || !at) return;
    at.querySelector("p")?.remove();
    if (text) at.append(Object.assign(document.createElement("p"), { textContent: text }));
  };
  tell("Loading…");
  // Not for each part that the arrow keys pass by.
  const loading = new Promise((r) => setTimeout(r, 120)).then(() => (view.shows === shows ? api.model(part, n, m) : Promise.reject("")));
  after(loading);
  loading.then(
    (model) => {
      if (view.shows !== shows) return; // another one was chosen meanwhile
      viewer.show(model, m.parts, "ghost");
      tell("");
    },
    (e) => {
      if (view.shows !== shows) return;
      tell(String(e));
      view.shows = "";
    },
  );
}

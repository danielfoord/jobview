import * as api from "./api.ts";
import { type Html, html, plural } from "./format.ts";
import type { Recent, Start } from "./types.ts";
import { lastOpened } from "./work.ts";

// Which project is open: the start screen, and New, Open and Move. Afterwards the page is loaded anew, so that nothing
// of the project before stays behind.

const box = document.getElementById("new") as HTMLDialogElement;

/** Said once the page is there again. */
export function news(): string {
  const text = sessionStorage.getItem("news") ?? "";
  sessionStorage.removeItem("news");
  return text;
}

function restart(text = ""): void {
  sessionStorage.setItem("news", text);
  location.reload();
}

const recent = (r: Recent) => html`<li><button data-recent="${r.path}" title="${r.path}"><span class="grow name">${r.name || r.path}</span><span class="muted name">${lastOpened(r)}</span></button></li>`;

export const screen = (s: Start, note = ""): Html => html`<div class="start"><header><svg aria-hidden="true"><use href="#mark"/></svg><div><h1>Open a project folder</h1><p>A folder of plain text files</p></div></header>
  <div><p class="muted">It has the parts, the purchases and the works orders. Keep it in git, like code. It can be a folder of its own, or one inside another repository, such as <code>workshop</code> beside the design that it is for.</p>
  ${s.error && html`<p class="note warn">${s.error}</p>`}${note && html`<p class="note warn" role="alert">${note}</p>`}
  <p class="actions"><button class="${!s.old && "primary"}" data-start="open">Open Folder…</button><button data-start="new">New Project…</button></p></div>
  ${s.recent.length > 0 && html`<section><div class="head"><span>Recent projects</span><button class="link" data-forget title="Empty this list. The projects stay.">Clear</button></div><ul class="rows">${s.recent.map(recent)}</ul></section>`}
  ${s.old && html`<div><h2>Coming from JobView 0.3 or older?</h2>
    <p>What you recorded is still on this computer, in a database. JobView can write it into a new project folder. It checks that everything arrived, and leaves the database as it is.</p>
    <p class="actions"><button class="primary" data-start="move">Move your data into a project folder…</button></p></div>`}</div>`;

export async function reopen(path: string): Promise<void> {
  await api.openProject(path);
  restart();
}

export async function open(): Promise<void> {
  const folder = await api.pickFolder("Open a project's folder");
  if (!folder) return;
  await reopen(folder);
}

export async function move(working: () => void): Promise<void> {
  const folder = await api.pickFolder("Choose a new or empty folder for the project, such as workshop in the design's repository");
  if (!folder) return;
  working();
  const r = await api.moveData(folder);
  const moved = [plural(r.parts, "part"), plural(r.orders, "works order"), plural(r.purchases, "purchase"), plural(r.models, "model file")].join(", ");
  restart(`Everything arrived, and was compared with the old database: ${moved}. Commit it to git next, in Changes.${r.left_out.length ? `\nLeft in the old database:\n${r.left_out.join("\n")}` : ""}`);
}

export function create(): void {
  box.innerHTML = html`<form autocomplete="off"><h2 id="new-title">New project</h2>
    <label class="wide">What do you want to make? <input name="name" required placeholder="Garden shed" /></label>
    <label class="wide">Stages of the work, one a line <textarea name="stages" rows="5" required>Decide and measure\nMake the parts\nPut it together</textarea></label>
    <p class="note warn" role="alert" hidden></p>
    <div class="actions"><button type="button" data-new-close>Cancel</button><button class="primary">Choose its folder…</button></div></form>`.text;
  box.showModal();
}

box.addEventListener("click", (event) => {
  if ((event.target as Element).closest("[data-new-close]")) box.close();
});
box.addEventListener("submit", async (event) => {
  event.preventDefault();
  event.stopPropagation();
  const form = new FormData(event.target as HTMLFormElement);
  try {
    const folder = await api.pickFolder("Choose a new or empty folder for the project, such as workshop in the design's repository");
    if (!folder) return;
    await api.newProject(folder, String(form.get("name")), String(form.get("stages")).split("\n"));
    restart();
  } catch (e) {
    const says = box.querySelector<HTMLElement>('[role="alert"]')!;
    [says.hidden, says.textContent] = [false, String(e)];
  }
});

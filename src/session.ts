// Opening a project, and keeping up with its files.

import { lookAtGit, say } from "./act.ts";
import * as api from "./api.ts";
import { $, detail, main, searchBox } from "./dom.ts";
import { draw, fill } from "./draw.ts";
import * as edit from "./edit.ts";
import { html } from "./format.ts";
import { drawn, drawStatus } from "./frame.ts";
import { place, views } from "./pages/model.ts";
import { project, take } from "./project.ts";
import { record } from "./record.ts";
import * as begin from "./start.ts";
import { themeButton } from "./theme.ts";
import { open, ui } from "./ui.ts";
import { offerUpdates } from "./updates.ts";

let started = false;

// Something else recorded a change. Not while the user is writing: drawing again would lose the text.
let stale = false;

/** One of the files, so far. */
let unreadable = false;

async function refresh(): Promise<void> {
  if (!stale || record.open || edit.isOpen() || document.activeElement?.closest("form, textarea, [data-price]")) return;
  stale = false;
  try {
    if (!project.state) return await start();
    take(await api.load());
    if (unreadable) say("");
    unreadable = false;
    draw();
    await lookAtGit();
  } catch (e) {
    // A file was changed by hand and isn't right yet. What was shown stays until it is.
    unreadable = true;
    say(String(e), true);
  }
}

api.onChange(() => {
  stale = true;
  void refresh();
});
document.addEventListener("focusout", () => setTimeout(refresh, 300));
record.addEventListener("close", () => void refresh());

edit.start({
  state: () => project.state,
  take: (s, says) => {
    take(s);
    draw();
    say(says);
  },
  changed: () => {
    drawStatus();
    void refresh();
  },
});

/** Opens another project, or makes one. */
export async function startAt(what: string): Promise<void> {
  if (edit.waits() || ui.commenting || ui.designing) return say(ui.commenting || ui.designing ? "Save or cancel what you are writing first." : "Make or discard the changes that wait first.", true);
  const fail = async (e: unknown) => (project.state ? say(String(e), true) : fill(main, begin.screen(await api.start(), String(e))));
  if (what === "new") begin.create();
  else if (what === "open") await begin.open().catch(fail);
  else await begin.move(() => fill(main, html`<p class="pad muted" role="status">Moving your data, and comparing it…</p>`)).catch(fail);
}

export const checkForUpdates = offerUpdates("JobView", searchBox);

// The edges and the parts without a colour of their own go by the theme.
export const setTheme = themeButton($<HTMLButtonElement>("theme"), () => {
  views.forEach((v) => (v.shows = ""));
  [main, detail].forEach(place);
});

/** Gets the list and draws all of it. If there is no list to be had, the window says why. */
export async function start(): Promise<void> {
  try {
    const now = await api.start();
    document.body.classList.toggle("closed", !now.project);
    if (!now.project) return fill(main, begin.screen(now));
    take(await api.load());
  } catch (e) {
    fill(main, drawn("The project", () => { throw e; }));
    return;
  }
  open.add(`/${project.state.root}`);
  draw();
  if (started) return;
  started = true;
  say(begin.news());
  void lookAtGit();
  // The user may have committed or pulled in the meantime.
  window.addEventListener("focus", () => void lookAtGit());
}

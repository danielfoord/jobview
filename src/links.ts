// Shows what another app asks for with a `jobview://` link.

import { goTo, say, showPart } from "./act.ts";
import * as api from "./api.ts";
import { $ } from "./dom.ts";
import { draw } from "./draw.ts";
import * as edit from "./edit.ts";
import { html } from "./format.ts";
import { project, take } from "./project.ts";
import { reopen } from "./start.ts";
import type { Link } from "./types.ts";
import { ui } from "./ui.ts";

const box = $<HTMLDialogElement>("link");

/** Asked about: it is in another project than the one that is open. */
let other: Link | null = null;

/** The page is loaded anew for another project. This is what it is to show then. */
const AFTER = "link";

async function show({ part, order }: Pick<Link, "part" | "order">): Promise<void> {
  if (!project.state || !(part || order)) return;
  const there = () => (part ? project.parts.has(part) : project.orders.has(order!));
  // Another program may have added it a moment ago.
  if (!there()) {
    take(await api.load());
    draw();
  }
  if (!there()) return say(`The link is to the ${part ? "part" : "works order"} “${part ?? order}”, which isn't in this project.`, true);
  say("");
  if (order) return goTo(order);
  showPart(part!);
}

async function openOther(link: Link): Promise<void> {
  sessionStorage.setItem(AFTER, JSON.stringify(link));
  try {
    await reopen(link.project);
  } catch (e) {
    sessionStorage.removeItem(AFTER);
    throw e;
  }
}

async function follow(): Promise<void> {
  try {
    const link = await api.asked();
    if (!link) return;
    if (link.open) {
      box.close();
      return await show(link);
    }
    if (!project.state) return await openOther(link);
    other = link;
    const waits = edit.waits() > 0 || ui.commenting !== null || ui.designing !== null;
    box.innerHTML = html`<form><h2 id="link-title">Open ${link.name}?</h2>
      <p>${link.part || link.order ? html`A link from another app is to the ${link.part ? "part" : "works order"} “${link.part ?? link.order}” there.` : "A link from another app is to that project."} ${project.state.name} is open now.</p>
      ${waits && html`<p class="note warn">${ui.commenting || ui.designing ? "Save or cancel what you are writing first." : "Make or discard the changes that wait first."} Then open the link again.</p>`}
      <div class="actions"><button type="button" data-link-close>${waits ? "Close" : "Cancel"}</button>${!waits && html`<button class="primary">Open</button>`}</div></form>`.text;
    if (!box.open) box.showModal();
  } catch (e) {
    say(String(e), true);
  }
}

box.addEventListener("click", (event) => {
  if ((event.target as Element).closest("[data-link-close]")) box.close();
});
box.addEventListener("submit", (event) => {
  event.preventDefault();
  event.stopPropagation();
  box.close();
  if (other) void openOther(other).catch((e) => say(String(e), true));
});

/** Once the page has its project, if it has one. */
export async function start(): Promise<void> {
  const link = sessionStorage.getItem(AFTER);
  sessionStorage.removeItem(AFTER);
  if (link) await show(JSON.parse(link));
  api.onLink(() => void follow());
  await follow();
}

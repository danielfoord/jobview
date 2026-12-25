// Starts the window.

import { say } from "./act.ts";
import * as api from "./api.ts";
import "./commands.ts";
import { $, detail } from "./dom.ts";
import "./input.ts";
import * as links from "./links.ts";
import { start } from "./session.ts";

// The widths of the panes, kept.
for (const split of document.querySelectorAll<HTMLElement>("[data-split]")) {
  const pane = $(split.dataset.split!);
  const key = `width:${pane.id}`;
  const set = (width: number) => (pane.style.flexBasis = `${Math.round(Math.min(Math.max(width, 220), 560))}px`);
  const kept = Number(localStorage.getItem(key));
  if (kept) set(kept);
  split.addEventListener("pointerdown", (down) => {
    const [from, way] = [pane.offsetWidth, pane === detail ? -1 : 1];
    split.setPointerCapture(down.pointerId);
    split.onpointermove = (e) => set(from + (e.clientX - down.clientX) * way);
    split.onlostpointercapture = () => {
      split.onpointermove = null;
      localStorage.setItem(key, String(pane.offsetWidth));
    };
  });
}

// What nothing else caught.
window.addEventListener("error", (e) => e.error && unexpected(e.error));
window.addEventListener("unhandledrejection", (e) => unexpected(e.reason));

function unexpected(e: unknown): void {
  api.log(e instanceof Error ? (e.stack ?? e.message) : String(e));
  say(`Something went wrong: ${e instanceof Error ? e.message : e} The error log has more.`, true);
}

await start();
await links.start();

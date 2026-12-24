// The dialog for adding JobView to Claude Code.

import { say } from "./act.ts";
import * as api from "./api.ts";
import { $ } from "./dom.ts";
import { Html, html } from "./format.ts";
import type { Claude } from "./types.ts";

const claudeBox = $<HTMLDialogElement>("claude");

export async function openClaude(): Promise<void> {
  const now = await api.claude();
  drawClaude(now);
  if (!claudeBox.open) claudeBox.showModal();
}

function drawClaude({ state, command, by_hand }: Claude, note: Html | string = "", bad = false): void {
  const says = {
    missing: html`<p class="note warn">JobView can't find Claude Code on this computer. If it is installed, run this in a terminal:</p><p><code>${by_hand}</code></p>`,
    unsettled: html`<p class="note warn">Move JobView to Applications and start it from there. Then you can add it here.</p>`,
    off: html`<p>JobView isn't in Claude Code yet.</p>`,
    on: html`<p>JobView is in Claude Code, for every project on this computer.</p>`,
    other: html`<p class="note warn">Claude Code uses another JobView: <code>${command}</code></p>`,
  }[state];
  claudeBox.innerHTML = html`<form><h2 id="claude-title">Claude Code</h2>
    <p class="muted">Claude Code can read what JobView shows, and record purchases and finished work or change the list when you ask it to. Your data stays in JobView, but what Claude Code reads goes to Anthropic, like the rest of your conversation with it.</p>
    ${says}${note && html`<p class="note ${bad && "warn"}" role="status">${note}</p>`}
    <div class="actions">${(state === "on" || state === "other") && html`<button type="button" data-claude-do="remove">Remove from Claude Code</button>`}<button type="button" data-claude-do="close">Close</button>${(state === "off" || state === "other") && html`<button type="button" class="primary" data-claude-do="add">${state === "off" ? "Add to Claude Code" : "Use this JobView"}</button>`}</div></form>`.text;
}

claudeBox.addEventListener("click", async (event) => {
  const todo = (event.target as Element).closest<HTMLElement>("[data-claude-do]")?.dataset.claudeDo;
  if (!todo) return;
  if (todo === "close") return claudeBox.close();
  for (const b of claudeBox.querySelectorAll("button")) b.disabled = b.dataset.claudeDo !== "close";
  let [note, bad] = [todo === "add" ? "Added. Claude Code has it from its next start." : "Removed. A Claude Code that is running keeps it until it ends.", false];
  try {
    await api.setClaude(todo === "add");
  } catch (e) {
    [note, bad] = [String(e), true];
  }
  try {
    drawClaude(await api.claude(), note, bad);
  } catch (e) {
    claudeBox.close();
    say(String(e), true);
  }
});

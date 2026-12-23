import * as api from "./api.ts";
import { type Html, type Value, day, html, plural } from "./format.ts";
import type { Commit, Git } from "./types.ts";

// The Changes page: what isn't in git yet, Commit, Push, and what was committed before. The history is git's own.

/** Once known. */
let git: Git | undefined;
let commits: Commit[] = [];
/** What git is doing for the user. */
let busy = "";
/** As far as it is written, since the page is drawn again meanwhile. */
const written = { message: "", address: "" };
/** Counts the looks, so that a slow answer doesn't replace a newer one. */
let looks = 0;

/** Asks git how the project stands. True if that is news. */
export async function look(withLog: boolean): Promise<boolean> {
  const mine = ++looks;
  const [now, log] = await Promise.all([api.gitState(), withLog ? api.gitLog() : commits]);
  if (mine !== looks || JSON.stringify([now, log]) === JSON.stringify([git, commits])) return false;
  [git, commits] = [now, log];
  return true;
}

export const uncommitted = () => git?.changed.length ?? 0;

/** For the status bar. The second says whether something is only on this computer, or only in the files. */
export function inShort(): [string, boolean] {
  if (!git) return ["", false];
  if (!git.git) return ["git isn't installed", true];
  if (!git.repository) return ["not in git", true];
  const open = [git.changed.length && `${plural(git.changed.length, "file")} not committed`, git.unpushed && `${plural(git.unpushed, "commit")} not pushed`].filter(Boolean);
  return open.length ? [open.join(", "), true] : ["committed and pushed", false];
}

export function page(folder: string, card: (title: string, body: Value, more?: Value) => Html): Html {
  if (!git) return html`<p class="pad muted">Asking git…</p>`;
  const off = busy && html`disabled`;
  if (!git.git) return html`<p class="pad">Git isn't installed on this computer, so JobView can't show what changed. The project is in ${folder}, as plain files.</p>`;
  if (!git.repository)
    return html`<div class="pad"><p>The project's folder isn't a git repository, so there is no history of it, and no way back to how it was.</p><p class="actions"><button class="primary" data-git="init" ${off}>Make it a repository</button></p></div>`;
  const { changed, ignored, unpushed, others, remote, branch } = git;
  return html`<div class="cols"><div class="col">
      ${card("Not committed", html`${changed.length ? html`<ul class="rows">${changed.map((c) => html`<li><span class="grow">${c.file}</span><span class="muted">${c.how}</span></li>`)}</ul>` : html`<p class="pad muted">Nothing. Everything is as it was last committed.</p>`}
        ${ignored.length > 0 && html`<p class="note warn">The repository is told to ignore ${ignored.join(", ")}, so that is never committed.</p>`}
        ${changed.length > 0 && html`<form id="commit"><label class="wide">What changed? <textarea name="message" rows="2" required placeholder="Bought the screws, and started on the frame">${written.message}</textarea></label><p class="actions"><button class="primary" ${off}>Commit ${plural(changed.length, "file")}</button><span class="muted">Only JobView's own files.</span></p></form>`}`)}
      ${card("Push", html`<div class="pad"><p>${unpushed ? html`<b>${plural(unpushed, "commit")} not pushed.</b> ${unpushed === 1 ? "It is" : "They are"} only on this computer.` : commits.length || remote ? "Everything that is committed is pushed." : "Nothing is committed yet."}</p>
        ${others > 0 && html`<p class="note warn others">Push sends the whole branch, with ${plural(others, "commit")} that ${others === 1 ? "isn't" : "aren't"} JobView's.</p>`}
        ${!branch && html`<p class="note warn">No branch is checked out here, so JobView can't push.</p>`}
        ${remote ? html`<p class="muted">Remote: ${remote}${branch && `, branch ${branch}`}</p><p class="actions"><button data-git="push" ${(off || !unpushed || !branch) && html`disabled`}>Push${branch && ` ${branch}`}</button></p>` : branch && html`<p class="muted">There is no remote yet. Make an empty repository wherever you keep yours, and give its address here.</p>`}</div>
        ${!remote && branch && html`<form id="remote"><label class="wide">Address of the remote <input name="address" value="${written.address}" required placeholder="https://… or git@…" /></label><p class="actions"><button ${off}>Add it</button></p></form>`}`)}
      ${busy && html`<p class="pad muted" role="status">${busy}</p>`}
    </div><div class="col">
      ${card("Committed", commits.length ? html`<ul class="rows log">${commits.map((c) => html`<li title="${c.id}"><span class="grow">${c.subject}<br /><span class="muted">${day(c.on.slice(0, 10))}, ${c.on.slice(11)} · ${c.by}</span></span>${!c.pushed && html`<span class="badge started">not pushed</span>`}</li>`)}</ul>` : html`<p class="pad muted">Nothing yet.</p>`, html`<span class="plain">What touched the project's files</span>`)}
    </div></div>`;
}

export function write(field: string, text: string): void {
  if (field === "message" || field === "address") written[field] = text;
}

/** Throws git's own reason if it can't be done. Gives what to say. */
export async function act(what: "init" | "commit" | "push" | "remote", draw: () => void): Promise<string> {
  if (busy) return "";
  busy = { init: "Making a repository…", commit: "Committing…", push: "Pushing…", remote: "Adding the remote…" }[what];
  draw();
  try {
    await api.gitDo(what, what === "commit" ? written.message : what === "remote" ? written.address : "");
    if (what === "commit") written.message = "";
    if (what === "remote") written.address = "";
    return { init: "The folder is a repository now. Commit the files next.", commit: "Committed.", push: "Pushed.", remote: "Remote added. Push next." }[what];
  } finally {
    busy = "";
    await look(true).catch((e) => api.log(String(e)));
    draw();
  }
}

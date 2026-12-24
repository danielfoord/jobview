// The dialog with what is wrong with the list.

import { go, goTo } from "./act.ts";
import { $ } from "./dom.ts";
import { html, Html, plural } from "./format.ts";
import { prose } from "./pieces.ts";
import { partOf, project } from "./project.ts";
import { filter } from "./ui.ts";

const problemsBox = $<HTMLDialogElement>("problems");

export function openProblems(): void {
  const link = (key: string | null, of: ReadonlyMap<string, { name: string }>, what: "part" | "order") => key !== null && of.has(key) && html`<button type="button" class="small" data-show-${new Html(what)}="${key}">Show</button>`;
  problemsBox.innerHTML = html`<form><h2 id="problems-title">${project.state.problems[0]?.soft ? `${plural(project.state.problems.length, "gap")} in the list` : `${plural(project.state.problems.length, "problem")} with the list`}</h2>
    <p class="muted">${project.state.problems[0]?.soft ? "Everything works. Fill these in when you can." : "Everything else works. Figures that these touch may be wrong."}</p>
    <div class="scroll"><ul class="history">${project.state.problems.map((p) => html`<li><div class="grow"><p>${prose(p.text)}</p><p class="muted">${p.todo}</p></div>${link(p.order, project.orders, "order") || link(p.part, project.parts, "part")}</li>`)}</ul></div>
    <div class="actions"><button type="button" data-dialog-close>Close</button></div></form>`.text;
  if (!problemsBox.open) problemsBox.showModal();
}

problemsBox.addEventListener("click", (event) => {
  if ((event.target as Element).closest("[data-dialog-close]")) problemsBox.close();
});

problemsBox.addEventListener("click", (event) => {
  const d = (event.target as Element).closest<HTMLElement>("[data-show-part], [data-show-order]")?.dataset;
  if (!d) return;
  problemsBox.close();
  if (d.showOrder) goTo(d.showOrder);
  else if (partOf(d.showPart!).made) go({ page: "bom", selected: d.showPart! });
  else {
    filter.buying = "all";
    go({ page: "buying", selected: d.showPart! });
  }
});

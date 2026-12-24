// The bill of materials.

import { amount, Html, html } from "../format.ts";
import { costText, none, thumb } from "../pieces.ts";
import { project } from "../project.ts";
import { about } from "../screen.ts";
import { found, open, shut, ui } from "../ui.ts";

export function bomPage(): Html {
  const children = Map.groupBy(project.state.lines, (l) => l.parent);
  // A search opens the way to what it finds.
  const hits = new Map<string, boolean>();
  const hit = (key: string): boolean => {
    if (!hits.has(key)) hits.set(key, found(project.parts.get(key)?.name ?? key, project.parts.get(key)?.mpn ?? "") || (children.get(key) ?? []).some((l) => hit(l.child)));
    return hits.get(key)!;
  };
  const rows = (key: string, quantity: number, all: number, level: number, path: string): Html[] => {
    if (ui.search && !hit(key)) return [];
    const i = project.parts.get(key);
    // Named here too, and not only at the top: this is where it is missing.
    if (!i) return [html`<tr><td style="padding-left:${level * 18 + 6}px"><div class="named"><span class="twist"></span><span class="name bad">${key}: not in the parts list</span></div></td><td class="n">${amount(quantity)}</td><td class="n">${amount(all)}</td><td class="n cost muted">unknown</td></tr>`];
    about(i.name);
    const inside = children.get(key) ?? [];
    const here = `${path}/${key}`;
    const wide = ui.search ? !shut.has(here) : open.has(here);
    return [
      html`<tr data-part="${key}" data-spot="${here}" class="${(ui.spot ? ui.spot === here : ui.selected === key) && "on"}"><td style="padding-left:${level * 18 + 6}px"><div class="named">${inside.length ? html`<button class="twist" tabindex="-1" data-open="${here}" aria-expanded="${String(wide)}" aria-label="Parts of ${i.name}"></button>` : html`<span class="twist"></span>`}${thumb(i)}<span class="name" title="${i.name}">${i.name}</span></div></td><td class="n">${amount(quantity, i.unit)}</td><td class="n">${amount(all, i.unit)}</td><td class="n cost">${costText(i, all)}</td></tr>`,
      ...(wide ? inside.flatMap((l) => rows(l.child, l.quantity, all * l.quantity, level + 1, here)) : []),
    ];
  };
  const section = (name: string, of: string[]) => {
    const body = of.flatMap((k) => rows(k, 1, 1, 0, ""));
    return body.length > 0 && html`<tbody><tr class="part-head"><td colspan="4">${name}</td></tr>${body}</tbody>`;
  };
  const sections = [section(project.state.name, [project.state.root]), section("Trial pieces", project.state.parts.filter((i) => i.trial).map((i) => i.key))];
  if (!sections.some(Boolean)) return none("None.");
  return html`<table class="pick bom"><thead><tr><th>Part</th><th class="n q">Quantity</th><th class="n q">In all</th><th class="n c">Cost</th></tr></thead>${sections}</table>`;
}

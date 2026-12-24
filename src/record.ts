// The dialog for recording several purchases together.

import { apply, say } from "./act.ts";
import { $, message } from "./dom.ts";
import { draw } from "./draw.ts";
import { amount, html, plural, readMoney, sum, today } from "./format.ts";
import { partOf } from "./project.ts";
import { basket, filter } from "./ui.ts";

export const record = $<HTMLDialogElement>("record");

export function openRecord(): void {
  if (!basket.size) return say("Tick what you bought first, in Buying.");
  const shops = Map.groupBy([...basket].map((k) => partOf(k)), (i) => i.shop);
  const early = [...basket].filter((k) => !partOf(k).released).length;
  record.innerHTML = html`<form id="record-form"><h2 id="record-title">Record purchases</h2><p class="muted">This only notes what you bought. It orders nothing.</p>
    ${early > 0 && html`<p class="note warn">${plural(early, "part")} should wait for another works order.</p>`}
    ${[...shops].map(([shop, of], n) => html`<h3>${shop || "Shop not chosen"}</h3>${!shop && html`<label>Shop <input name="shop-${n}" /></label>`}
      <table><thead><tr><th>Part</th><th class="q">How many</th><th class="p">Paid in all, £</th></tr></thead><tbody>${of.map((i) => html`<tr data-line="${i.key}" data-shop="${shop ? "" : `shop-${n}`}"><td>${i.name}</td>
        <td><label class="named"><input name="packs" type="number" min="0" step="any" required value="${i.packs_to_buy || 1}" aria-label="How many ${i.name}" />${i.pack !== 1 && html`<span class="muted">× ${amount(i.pack, i.unit)}</span>`}</label></td>
        <td><input name="paid" inputmode="decimal" placeholder="unknown" aria-label="Paid for ${i.name}, £" /></td></tr>`)}</tbody></table>`)}
    <div class="fields"><label>Date <input name="date" type="date" required value="${today()}" /></label><label class="check"><input name="arrived" type="checkbox" /> It's all here already</label><button type="button" data-fill>Fill in the listed prices</button></div>
    <p class="muted" id="record-sum"></p>
    <div class="actions"><button type="button" data-cancel>Cancel</button><button class="primary">Record ${plural(basket.size, "purchase")}</button></div></form>`.text;
  record.showModal();
  sumRecord();
}

export const lines = () => [...record.querySelectorAll<HTMLElement>("[data-line]")].map((row) => {
  const field = (name: string) => row.querySelector<HTMLInputElement>(`[name="${name}"]`)!;
  return { row, part: row.dataset.line!, packs: field("packs"), paid: field("paid") };
});

export function sumRecord(): void {
  const paid = lines().map((l) => readMoney(l.paid.value));
  const blank = paid.filter((p) => p === null).length;
  $("record-sum").textContent = `In all: ${sum(paid.reduce<number>((t, p) => t + (p || 0), 0), blank ? `${blank} without an amount` : "")}.`;
}

export async function saveRecord(form: HTMLFormElement): Promise<void> {
  const data = new FormData(form);
  const bought = lines().map((l) => ({
    part: l.part,
    packs: Number(l.packs.value),
    paid: readMoney(l.paid.value),
    shop: l.row.dataset.shop ? String(data.get(l.row.dataset.shop) ?? "").trim() : partOf(l.part).shop,
  }));
  const wrong = lines().find((l) => Number.isNaN(readMoney(l.paid.value)));
  if (wrong) {
    wrong.paid.focus();
    $("record-sum").textContent = "Write the amount like 12.50.";
    return;
  }
  const was = [...basket];
  basket.clear();
  if (filter.buying === "ticked") filter.buying = "buy";
  if (await apply({ do: "buy", lines: bought, date: String(data.get("date")), arrived: data.get("arrived") === "on" })) {
    record.close();
    say(`${plural(bought.length, "purchase")} recorded.`);
  } else {
    was.forEach((k) => basket.add(k));
    $("record-sum").textContent = message.textContent;
    draw();
  }
}

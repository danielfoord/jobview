import type { Edit, Fit, Part, Kind, Order } from "./types.ts";

// From what is written in a form to the changes it stands for. Only what differs is sent: the rest may have been
// changed by Claude Code meanwhile.

export type Fields = Record<string, string>;
/** A line of a form that lists parts. */
export interface PartRow {
  part: string;
  quantity: string;
  used: boolean;
}

/** Throws what to tell the user if it isn't a number. */
export function readNumber(text: string, what: string): number {
  const t = text.trim().replace(/,(?=\d{3}\b)/g, "");
  if (!/^\d*\.?\d+$|^\d+\.$/.test(t)) throw `Write ${what} like 12 or 2.5.`;
  return Number(t);
}

const lines = (text: string) => text.split("\n").map((s) => s.trim()).filter(Boolean);
const same = (a: string[], b: string[]) => a.length === b.length && a.every((s, n) => s === b[n]);

/** One a line: the value, if it matters, and the footprint. */
export const writeFits = (fits: Fit[] = []) => fits.map((f) => [f.value, f.footprint].filter(Boolean).join(" ")).join("\n");
const readFits = (text: string): Fit[] => lines(text).map((l) => {
  const [, value = "", footprint] = /^(?:(.*)\s)?(\S+:\S+)$/.exec(l) ?? [];
  if (!footprint) throw `Write “${l}” with its footprint at the end, like 10k Resistor_SMD:R_0603_1608Metric.`;
  return value.trim() ? { value: value.trim(), footprint } : { footprint };
});

/** Those of `now` that differ from `was`. */
function differing<T extends object>(was: T, now: T): Partial<T> {
  return Object.fromEntries(Object.entries(now).filter(([k, v]) => v !== (was as Record<string, unknown>)[k])) as Partial<T>;
}

export function newPart(f: Fields, uses: { order: string; quantity: string }[]): Edit[] {
  if (!f.name?.trim()) return [];
  const orders = uses.filter((u) => u.order.trim()).map((u) => ({ order: u.order.trim(), quantity: readNumber(u.quantity, `how many ${u.order.trim()} takes`) }));
  return [{
    do: "add_part", name: f.name.trim(), category: f.category!.trim(), mpn: f.mpn!.trim(), unit: f.unit!.trim(), pack: readNumber(f.pack || "1", "the pack size"), material: (f.material ?? "").trim(), bare_board: f.bare_board === "on", fits: readFits(f.fits ?? ""), comments: f.comments!.trim(),
    do_not_order_before: f.gate!.trim() || null, price: f.price!.trim() ? readNumber(f.price!.replace("£", ""), "the price") : null, shop: f.shop!.trim(), url: f.url!.trim(), orders,
  }];
}

/** `gate`: how the form shows the order that the part waits for. */
export function changedPart(i: Part, gate: string, f: Fields): Edit[] {
  const was = { name: i.name, category: i.category, mpn: i.mpn, unit: i.unit, pack: i.pack, material: i.material, bare_board: i.bare_board, do_not_order_before: gate || null };
  // The form has it only for what is bought, and says nothing about a box that isn't ticked.
  const bought = f.material !== undefined;
  const now = {
    name: f.name!.trim(), category: f.category!.trim(), mpn: (f.mpn ?? i.mpn).trim(), unit: (f.unit ?? i.unit).trim(), pack: f.pack === undefined ? i.pack : readNumber(f.pack, "the pack size"),
    material: bought ? f.material!.trim() : i.material, bare_board: bought ? f.bare_board === "on" : i.bare_board,
    do_not_order_before: f.gate === undefined ? was.do_not_order_before : f.gate.trim() || null,
  };
  const change: Partial<typeof now> & { fits?: Fit[] } = differing(was, now);
  if (f.fits !== undefined && !same(lines(f.fits), lines(writeFits(i.fits)))) change.fits = readFits(f.fits);
  return Object.keys(change).length ? [{ do: "change_part", part: i.key, ...change }] : [];
}

const readRows = (rows: PartRow[]) => rows.filter((r) => r.part.trim()).map((r) => ({ part: r.part.trim(), quantity: readNumber(r.quantity, `how many of ${r.part.trim()}`), used_up: r.used }));

/** `rows` name the order's parts by `name`. One that is gone is taken out. */
export function orderParts(o: Order, name: (key: string) => string, rows: PartRow[]): Edit[] {
  const was = [...Object.entries(o.parts).map(([k, q]) => ({ part: name(k), quantity: q, used_up: true })), ...Object.entries(o.needs).map(([k, q]) => ({ part: name(k), quantity: q, used_up: false }))];
  const now = readRows(rows);
  const twice = now.find((r, n) => now.findIndex((x) => x.part === r.part) !== n);
  if (twice) throw `${twice.part} is there twice.`;
  const parts = [
    ...was.filter((w) => !now.some((r) => r.part === w.part)).map((w) => ({ part: w.part, quantity: 0 })),
    ...now.filter((r) => !was.some((w) => w.part === r.part && w.quantity === r.quantity && w.used_up === r.used_up)),
  ];
  return parts.length ? [{ do: "set_order_parts", order: o.key, parts }] : [];
}

export function newOrder(f: Fields, after: string[], rows: PartRow[]): Edit[] {
  if (!f.name?.trim()) return [];
  const makes = f.makes!.trim() || null;
  const order: Edit = {
    do: "add_order", name: f.name.trim(), stage: f.stage!, kind: (f.kind || null) as Kind | null, makes, quantity: makes ? readNumber(f.quantity || "1", "how many it makes") : null, hold: f.hold!.trim(),
    comments: f.comments!.trim(), file: f.file!.trim(), after: after.map((a) => a.trim()).filter(Boolean), steps: lines(f.steps!), parts: readRows(rows),
  };
  // Said by hand, so that a misspelt name doesn't make a new part.
  return makes && f.fresh ? [{ do: "add_part", name: makes, made: true, category: f.stage! }, order] : [order];
}

/** `was`: how the form shows the orders it waits for. */
export function changedOrder(o: Order, was: string[], f: Fields, after: string[]): Edit[] {
  const change: Record<string, unknown> = differing(
    { name: o.name, stage: o.stage, kind: o.kind, hold: o.hold, file: o.file, quantity: o.quantity },
    {
      name: f.name!.trim(), stage: f.stage!, kind: (f.kind === undefined ? o.kind : f.kind || null) as Kind | null, hold: (f.hold ?? o.hold).trim(), file: f.file!.trim(),
      quantity: f.quantity === undefined ? o.quantity : readNumber(f.quantity, "how many it makes"),
    },
  );
  const [waits, steps] = [after.map((a) => a.trim()).filter(Boolean), f.steps === undefined ? null : lines(f.steps)];
  if (!same(was, waits)) change.after = waits;
  if (steps && !same(o.steps.map((s) => s.text), steps)) change.steps = steps;
  return Object.keys(change).length ? [{ do: "change_order", order: o.key, ...change }] : [];
}

export function retirement(i: Part, f: Fields): Edit[] {
  if (f.how !== "replaced") return [{ do: "retire_part", part: i.key }];
  if (!f.by?.trim()) return [];
  return [{ do: "retire_part", part: i.key, replaced_by: f.by.trim(), each: readNumber(f.each || "1", "how many take its place") }];
}

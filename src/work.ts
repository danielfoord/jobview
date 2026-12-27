// What the pages say about works orders, ticked parts and recent projects, in words. No page is needed for it: see work.test.ts.
import { day, orderNumber, plural, sum, today } from "./format.ts";
import type { Check, Design, Part, Phase, Kind, Order, Recent, Status } from "./types.ts";

export const STATUS: Record<Status, string> = { waiting: "Waiting", ready: "Ready", started: "Started", done: "Done" };

export const KIND: Record<Kind, string> = { decide: "Decide", design: "Design", print: "Print", solder: "Solder", assemble: "Assemble", check: "Check" };

export const PHASE: Record<Phase, string> = { requirements: "Requirements", research: "Research", decisions: "Decisions", model: "Model", checks: "Checks", review: "Review", trial: "Trial piece", released: "Released" };

/** How much of a design only the user can say: which option, whether an assumption or a revision is right, and what it is all for. */
export const asks = (d: Design) => d.to_settle.length + d.assumptions.length + (d.requirements.length ? 0 : 1) + (d.to_review ? 1 : 0) + (d.to_try ? 1 : 0);
export const asksText = (d: Design) =>
  [d.to_review && `revision ${d.to_review}`, d.to_try && "the trial piece", d.to_settle.length && plural(d.to_settle.length, "question"), d.assumptions.length && plural(d.assumptions.length, "assumption"), !d.requirements.length && "what it has to do"].filter(Boolean).join(", ");

/** How a test went and who says so: what JobView tested itself never looks like what Claude reports. With the badge's class. */
export function checkText({ outcome, by }: Pick<Check, "outcome" | "by">): { badge: string; look: string; who: string } {
  if (!outcome) return { badge: "Not tested", look: "", who: "" };
  if (outcome === "assumed") return { badge: "Assumed", look: "started", who: "Claude assumes it" };
  const own = by === "jobview";
  if (outcome === "failed") return { badge: "Failed", look: "wrong", who: own ? "Tested by JobView" : "Claude says so" };
  return own ? { badge: "Passed", look: "done", who: "Tested by JobView" } : { badge: "Reported", look: "", who: "Claude says it passed" };
}
/** The user can't approve a revision with one of these. */
export const inTheWay = (c: Pick<Check, "outcome">) => !c.outcome || c.outcome === "failed";

type Way = Pick<Order, "key" | "kind" | "makes" | "after">;

/** The orders to design a part: those that the making of it waits for. */
export function designOrders<O extends Way>(part: string, all: O[]): O[] {
  const first = new Set(all.filter((o) => o.makes === part).flatMap((o) => o.after));
  return all.filter((o) => o.kind === "design" && first.has(o.key));
}

/** The parts that an order is about the design of: what waits for it makes them. Of any other order, what it makes. */
export const designedIn = (o: Way, all: Way[]) => [...new Set((o.kind === "design" ? all.filter((l) => l.after.includes(o.key)) : [o]).flatMap((l) => l.makes ?? []))];

/** The places of the steps to show in short: the last one that is ticked, and the next three. */
export function nextSteps(steps: Order["steps"]): number[] {
  const last = steps.findLastIndex((s) => s.done);
  const open = steps.flatMap((s, n) => (s.done ? [] : [n])).slice(0, 3);
  return (last < 0 ? open : [last, ...open]).sort((a, b) => a - b);
}

/** What an order still lacks. */
export interface Lacking {
  buy: unknown[];
  /** Those of them that may be bought now. */
  now: unknown[];
  coming: unknown[];
  make: unknown[];
  orders: { number: number }[];
  holds: string[];
  /** Those that aren't approved. */
  designs: unknown[];
  /** Those whose trial piece another order makes first. */
  trials: unknown[];
  gone: string[];
}

/**
 * How an order stands. If it waits for one kind of thing only, just that. `short` names only one of the things that
 * it waits for: what can be bought now, as that is what the button beside it is for, or else what holds it up most.
 */
export function stateText(o: Pick<Order, "status" | "steps" | "no_source">, l: Lacking, short = false): string {
  if (o.status === "started") return `Started${o.steps.length ? `, ${o.steps.filter((s) => s.done).length} of ${plural(o.steps.length, "step")}` : ""}`;
  if (o.status !== "waiting") return STATUS[o.status];
  const kinds = [l.gone, l.holds, l.designs, l.trials, l.orders, l.make, l.buy, l.coming].filter((k) => k.length).length;
  if (short && kinds > 1) {
    const none = { gone: [], holds: [], designs: [], trials: [], orders: [], make: [], buy: [], now: [], coming: [] };
    const first = l.now.length ? "buy" : (["gone", "holds", "designs", "trials", "orders", "make", "buy", "coming"] as const).find((k) => l[k].length)!;
    return stateText({ ...o, no_source: [] }, { ...none, [first]: l[first] });
  }
  const source = !short && o.no_source.length > 0 && `${o.no_source.length} without a source`;
  if (kinds === 1) {
    if (l.holds.length) return "Not designed yet";
    if (l.designs.length) return "Waits for its design";
    if (l.trials.length) return "Waits for the trial piece";
    if (l.make.length) return `${plural(l.make.length, "part")} to make`;
    if (l.buy.length) return [`${plural(l.buy.length, "part")} to buy`, source].filter(Boolean).join(", ");
    if (l.coming.length) return `${plural(l.coming.length, "part")} on the way`;
  }
  if (!kinds) return STATUS.waiting;
  const first = l.orders.map((a) => orderNumber(a.number));
  return `Waits for ${[l.gone.length && "something that isn't in the list", l.holds.length ? "a design" : l.designs.length && "its design", l.trials.length && "the trial piece", first.length > 3 ? plural(first.length, "order") : first.join(", "), l.make.length && `${l.make.length} to make`, l.buy.length && `${l.buy.length} to buy`, source, l.coming.length && `${l.coming.length} on the way`].filter(Boolean).join(", ")}`;
}

/** The one thing to do next with an order, if there is one. */
export function mainAction(status: Status, l: Pick<Lacking, "now">): "start" | "buy" | "finish" | null {
  if (status === "ready") return "start";
  if (status === "started") return "finish";
  return status === "waiting" && l.now.length ? "buy" : null;
}

/** What isn't known yet about an amount of money. */
export function unknowns({ unpriced = 0, foreign = 0, undesigned = 0 }): string {
  return [unpriced && `${unpriced} without a price`, foreign && `${foreign} not priced in pounds`, undesigned && `${undesigned} not designed`].filter(Boolean).join(", ");
}

type Stock = Pick<Part, "key" | "pack" | "bought" | "arrived" | "free">;

/**
 * What to buy so that all of these orders can start: each part once, with the packs that do for all of them together,
 * and the orders that lack it. In the order of the work. `buy`: what an order lacks by itself.
 */
export function shopping<I extends Stock, O extends Pick<Order, "parts" | "needs">>(waiting: { o: O; buy: I[] }[]): { i: I; packs: number; for: O[] }[] {
  const all = new Map<string, { i: I; for: O[] }>();
  for (const { o, buy } of waiting) for (const i of buy) all.set(i.key, { i, for: [...(all.get(i.key)?.for ?? []), o] });
  return [...all.values()].map((of) => {
    const { key, pack, bought, arrived, free } = of.i;
    // Another of these orders may have enough by itself, and still take some of it.
    const used = waiting.reduce((t, { o }) => t + (o.parts[key] ?? 0), 0);
    const most = Math.max(0, ...waiting.map(({ o }) => o.needs[key] ?? 0));
    const short = Math.max(used - free, most - arrived) - (bought - arrived);
    return { ...of, packs: Math.ceil(short / pack - 1e-6) };
  });
}

type Priced = Pick<Part, "price" | "sources" | "packs_to_buy">;

/** Its price is known, but not in pounds. It is shown as quoted and is in no total. */
export const isForeign = (i: Pick<Part, "price" | "sources">) => i.price === null && i.sources[0]?.price != null;
export const unpricedOf = (of: Pick<Part, "price" | "sources">[]) => ({ unpriced: of.filter((i) => i.price === null && !isForeign(i)).length, foreign: of.filter(isForeign).length });
export const priced = (cost: number, unknown: { unpriced: number; foreign: number }) => (cost > 0 || unknowns(unknown) ? sum(cost, unknowns(unknown)) : "");

/** What is still to buy of these. */
export const total = (of: Priced[]) => priced(of.reduce((t, i) => t + (i.price ?? 0) * i.packs_to_buy, 0), unpricedOf(of.filter((i) => i.packs_to_buy > 0)));

/** What the ticked parts cost, in the numbers that Record begins with: one of what isn't needed. */
export const tickedTotal = (of: Priced[]) => total(of.map((i) => ({ ...i, packs_to_buy: i.packs_to_buy || 1 })));

/** Its folder, and when it was open last. */
export function lastOpened({ path, opened }: Recent, now = today()): string {
  const on = opened === null ? "" : today(new Date(opened * 1000));
  return [path.split(/[\\/]/).filter(Boolean).pop() ?? path, on && (on === now ? "today" : day(on))].filter(Boolean).join(", ");
}

/** The rows of the bill of materials to fold out for a part to be seen: the shortest way to it. Nothing if it is in none. */
export function wayTo(lines: readonly { parent: string; child: string }[], from: readonly string[], key: string): string[] {
  const seen = new Set(from);
  const left = from.map((k) => [k]);
  for (let way = left.shift(); way; way = left.shift()) {
    if (way.at(-1) === key) return way.slice(1).map((_, n) => `/${way!.slice(0, n + 1).join("/")}`);
    for (const { child } of lines.filter((l) => l.parent === way!.at(-1))) {
      if (!seen.has(child)) left.push([...way, child]);
      seen.add(child);
    }
  }
  return [];
}

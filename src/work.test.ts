import assert from "node:assert/strict";
import { test } from "node:test";
import { type Lacking, lastOpened, mainAction, nextSteps, stateText, tickedTotal, total } from "./work.ts";
import type { Item, Source, Status } from "./types.ts";

const steps = (ticks: string) => [...ticks].map((t, n) => ({ text: `${n}`, done: t === "x" }));
const lacks = (some: Partial<Lacking>): Lacking => ({ buy: [], now: [], coming: [], make: [], orders: [], holds: [], gone: [], ...some });
const order = (status: Status, ticks = "", no_source: string[] = []) => ({ status, steps: steps(ticks), no_source });

test("What's next has the last ticked step and the next three", () => {
  assert.deepEqual(nextSteps(steps("-----")), [0, 1, 2]);
  assert.deepEqual(nextSteps(steps("xx-----")), [1, 2, 3, 4]);
  assert.deepEqual(nextSteps(steps("xxx-")), [2, 3]);
  assert.deepEqual(nextSteps(steps("xx")), [1]);
  assert.deepEqual(nextSteps([]), []);
  // Ticked out of order: the one just ticked stays, in its place.
  assert.deepEqual(nextSteps(steps("x-x--")), [1, 2, 3, 4]);
  assert.deepEqual(nextSteps(steps("----x-")), [0, 1, 2, 4]);
});

test("the state of an order is in words", () => {
  assert.equal(stateText(order("ready", "--"), lacks({})), "Ready");
  assert.equal(stateText(order("done", "xx"), lacks({})), "Done");
  assert.equal(stateText(order("started", "x-"), lacks({})), "Started, 1 of 2 steps");
  assert.equal(stateText(order("started"), lacks({})), "Started");
  assert.equal(stateText(order("waiting"), lacks({ buy: [1, 2, 3] })), "3 parts to buy");
  assert.equal(stateText(order("waiting", "", ["a"]), lacks({ buy: [1] })), "1 part to buy, 1 without a source");
  assert.equal(stateText(order("waiting"), lacks({ make: [1] })), "1 part to make");
  assert.equal(stateText(order("waiting"), lacks({ coming: [1, 2] })), "2 parts on the way");
  assert.equal(stateText(order("waiting"), lacks({ holds: ["Nobody has drawn it."] })), "Not designed yet");
  assert.equal(stateText(order("waiting"), lacks({ orders: [{ number: 1 }, { number: 12 }] })), "Waits for WO-001, WO-012");
  assert.equal(stateText(order("waiting"), lacks({ orders: [1, 2, 3, 4].map((number) => ({ number })) })), "Waits for 4 orders");
  assert.equal(stateText(order("waiting"), lacks({ gone: ["x"] })), "Waits for something that isn't in the list");
  assert.equal(stateText(order("waiting"), lacks({})), "Waiting");
});

test("an order that waits for several things names them all, or in short the first", () => {
  const l = lacks({ holds: ["x"], orders: [{ number: 5 }], buy: [1, 2], coming: [1] });
  assert.equal(stateText(order("waiting", "", ["a"]), l), "Waits for a design, WO-005, 2 to buy, 1 without a source, 1 on the way");
  assert.equal(stateText(order("waiting", "", ["a"]), l, true), "Not designed yet");
  assert.equal(stateText(order("waiting"), lacks({ orders: [{ number: 5 }], buy: [1] }), true), "Waits for WO-005");
  assert.equal(stateText(order("waiting", "", ["a"]), lacks({ buy: [1, 2], coming: [1] }), true), "2 parts to buy");
  // The button is Show what to buy.
  assert.equal(stateText(order("waiting"), lacks({ make: [1], buy: [1, 2], now: [1] }), true), "2 parts to buy");
});

test("an order has one main button, or none", () => {
  assert.equal(mainAction("ready", lacks({})), "start");
  assert.equal(mainAction("started", lacks({})), "finish");
  assert.equal(mainAction("done", lacks({})), null);
  assert.equal(mainAction("waiting", lacks({ buy: [1, 2], now: [1] })), "buy");
  assert.equal(mainAction("waiting", lacks({ buy: [1] })), null, "nothing of it may be bought yet");
  assert.equal(mainAction("waiting", lacks({ orders: [{ number: 1 }] })), null);
});

const part = (price: number | null, packs_to_buy: number, quoted: number | null = null): Pick<Item, "price" | "sources" | "packs_to_buy"> => ({ price, packs_to_buy, sources: [{ price: quoted } as Source] });

test("the total of ticked parts says what it lacks", () => {
  assert.equal(tickedTotal([part(4, 1), part(6, 2)]), "£16.00");
  assert.equal(tickedTotal([part(4, 1), part(null, 1)]), "at least £4.00 + 1 without a price");
  assert.equal(tickedTotal([part(4, 1), part(null, 1, 9)]), "at least £4.00 + 1 not priced in pounds");
  assert.equal(tickedTotal([part(null, 2)]), "1 without a price");
  // Not needed any more, and ticked all the same: Record begins with one of it.
  assert.equal(tickedTotal([part(4, 0), part(null, 0)]), "at least £4.00 + 1 without a price");
  assert.equal(total([part(4, 0), part(null, 0)]), "");
});

test("a recent project has its folder and the day", () => {
  const opened = new Date(2026, 11, 14, 23, 30).getTime() / 1000;
  assert.equal(lastOpened({ path: "/made/up/garden-shed", name: "", opened }, "2026-12-14"), "garden-shed, today");
  assert.equal(lastOpened({ path: "C:\\made up\\Garden shed\\", name: "", opened }, "2026-12-23"), "Garden shed, 14 Dec 2026");
  assert.equal(lastOpened({ path: "/made/up/desk/", name: "", opened: null }, "2026-12-23"), "desk");
});

import assert from "node:assert/strict";
import { test } from "node:test";
import { asks, asksText, checkText, designedIn, designOrders, inTheWay, lastOpened, mainAction, nextSteps, shopping, stateText, tickedTotal, total, type Lacking, wayTo } from "./work.ts";
import type { Design, Kind, Part, Source, Status } from "./types.ts";

const steps = (ticks: string) => [...ticks].map((t, n) => ({ text: `${n}`, done: t === "x" }));
const lacks = (some: Partial<Lacking>): Lacking => ({ buy: [], now: [], coming: [], make: [], orders: [], holds: [], designs: [], trials: [], gone: [], ...some });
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
  assert.equal(stateText(order("waiting"), lacks({ designs: [1] })), "Waits for its design");
  assert.equal(stateText(order("waiting"), lacks({ designs: [1], buy: [1] })), "Waits for its design, 1 to buy");
  assert.equal(stateText(order("waiting"), lacks({ designs: [1], buy: [1] }), true), "Waits for its design");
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

const part = (price: number | null, packs_to_buy: number, quoted: number | null = null): Pick<Part, "price" | "sources" | "packs_to_buy"> => ({ price, packs_to_buy, sources: [{ price: quoted } as Source] });

test("the total of ticked parts says what it lacks", () => {
  assert.equal(tickedTotal([part(4, 1), part(6, 2)]), "£16.00");
  assert.equal(tickedTotal([part(4, 1), part(null, 1)]), "at least £4.00 + 1 without a price");
  assert.equal(tickedTotal([part(4, 1), part(null, 1, 9)]), "at least £4.00 + 1 not priced in pounds");
  assert.equal(tickedTotal([part(null, 2)]), "1 without a price");
  // Not needed any more, and ticked all the same: Record begins with one of it.
  assert.equal(tickedTotal([part(4, 0), part(null, 0)]), "at least £4.00 + 1 without a price");
  assert.equal(total([part(4, 0), part(null, 0)]), "");
});

test("what to buy is each part once, with the packs for all the orders that lack it", () => {
  const stock = (key: string, pack: number, free = 0, bought = free, arrived = free) => ({ key, pack, free, bought, arrived });
  const job = (name: string, parts: Record<string, number>, needs: Record<string, number> = {}) => ({ name, parts, needs });
  const bought = (of: Parameters<typeof shopping<ReturnType<typeof stock>, ReturnType<typeof job>>>[0]) => shopping(of).map((b) => [b.i.key, b.packs, b.for.map((o) => o.name).join(" ")]);
  const [black, white] = [stock("black", 1000), stock("white", 1000)];
  const [face, caps, big] = [job("face", { black: 300 }), job("caps", { black: 4, white: 4 }), job("big", { black: 900 })];
  assert.deepEqual(bought([{ o: face, buy: [black] }, { o: caps, buy: [black, white] }]), [["black", 1, "face caps"], ["white", 1, "caps"]], "one roll does for both");
  assert.deepEqual(bought([{ o: face, buy: [black] }, { o: big, buy: [black] }]), [["black", 2, "face big"]], "together they need more than a roll");
  // One roll is here with 250 left, and another is on its way.
  assert.deepEqual(bought([{ o: big, buy: [stock("black", 1000, 250)] }]), [["black", 1, "big"]]);
  assert.deepEqual(bought([{ o: job("huge", { black: 1400 }), buy: [stock("black", 1000, 250, 2000, 1000)] }]), [["black", 1, "huge"]]);
  // There is enough for the small one, but not for both.
  const some = stock("black", 1000, 250);
  assert.deepEqual(bought([{ o: job("small", { black: 200 }), buy: [] }, { o: job("rest", { black: 1050 }), buy: [some] }]), [["black", 1, "rest"]]);
  assert.deepEqual(bought([{ o: job("small", { black: 201 }), buy: [] }, { o: job("rest", { black: 1050 }), buy: [some] }]), [["black", 2, "rest"]]);
  // What isn't used up is bought once.
  const tape = stock("tape", 1);
  assert.deepEqual(bought([{ o: job("a", {}, { tape: 1 }), buy: [tape] }, { o: job("b", {}, { tape: 1 }), buy: [tape] }]), [["tape", 1, "a b"]]);
  assert.deepEqual(bought([]), []);
});

test("a recent project has its folder and the day", () => {
  const opened = new Date(2026, 11, 14, 23, 30).getTime() / 1000;
  assert.equal(lastOpened({ path: "/made/up/garden-shed", name: "", opened }, "2026-12-14"), "garden-shed, today");
  assert.equal(lastOpened({ path: "C:\\made up\\Garden shed\\", name: "", opened }, "2026-12-23"), "Garden shed, 14 Dec 2026");
  assert.equal(lastOpened({ path: "/made/up/desk/", name: "", opened: null }, "2026-12-23"), "desk");
});

test("the way to a part folds out what is above it, by the shortest way", () => {
  const lines = [["shed", "door"], ["shed", "wall"], ["door", "frame"], ["frame", "screw"], ["wall", "screw"], ["screw", "door"]].map(([parent, child]) => ({ parent: parent!, child: child! }));
  assert.deepEqual(wayTo(lines, ["shed", "trial"], "screw"), ["/shed", "/shed/wall"]);
  assert.deepEqual(wayTo(lines, ["shed", "trial"], "frame"), ["/shed", "/shed/door"]);
  for (const none of ["shed", "trial", "glue"]) assert.deepEqual(wayTo(lines, ["shed", "trial"], none), []);
});

test("a design asks for what only the user can say", () => {
  const design = (some: Partial<Design>) => ({ requirements: [{ key: "R1", text: "It closes", source: "" }], to_settle: [], assumptions: [], ...some }) as unknown as Design;
  assert.equal(asks(design({})), 0);
  assert.equal(asksText(design({})), "");
  assert.equal(asks(design({ to_settle: ["D1", "D3"], assumptions: ["R1"] })), 3);
  assert.equal(asksText(design({ to_settle: ["D1", "D3"], assumptions: ["R1"] })), "2 questions, 1 assumption");
  assert.equal(asksText(design({ requirements: [] })), "what it has to do");
  assert.equal(asks(design({ to_review: 2 })), 1);
  assert.equal(asksText(design({ to_review: 2, assumptions: ["R1"] })), "revision 2, 1 assumption");
  assert.deepEqual([asks(design({ to_try: 2 })), asksText(design({ to_try: 2 }))], [1, "the trial piece"]);
});

test("what JobView tested never looks like what Claude reports", () => {
  const ways = (["passed", "failed", "assumed"] as const).flatMap((outcome) => (["jobview", "claude"] as const).map((by) => checkText({ outcome, by })));
  const [own, told] = ways as [ReturnType<typeof checkText>, ReturnType<typeof checkText>];
  assert.deepEqual([own.badge, own.who], ["Passed", "Tested by JobView"]);
  assert.deepEqual([told.badge, told.who], ["Reported", "Claude says it passed"]);
  assert.notEqual(own.look, told.look);
  assert.deepEqual([undefined, "passed", "failed", "assumed"].map((outcome) => inTheWay({ outcome } as { outcome?: "passed" })), [true, false, true, false]);
});

test("a design order is about the parts whose making waits for it", () => {
  const order = (key: string, kind: Kind | null, makes: string | null, after: string[] = []) => ({ key, kind, makes, after });
  const all = [order("ask", "decide", null), order("draw", "design", null, ["ask"]), order("lid", "print", "lid", ["draw", "ask"]), order("lid-2", "print", "lid", ["draw"]), order("box", "print", "box", ["draw"]), order("feet", null, "feet", ["ask"])];
  assert.deepEqual(designOrders("lid", all).map((o) => o.key), ["draw"]);
  assert.deepEqual(designOrders("feet", all), []);
  assert.deepEqual(designedIn(all[1]!, all), ["lid", "box"]);
  assert.deepEqual(designedIn(all[2]!, all), ["lid"]);
  assert.deepEqual(designedIn(all[0]!, all), []);
});

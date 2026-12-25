import assert from "node:assert/strict";
import test from "node:test";
import { changedOrder, changedPart, newOrder, newPart, orderParts, readNumber, retirement } from "./edits.ts";
import type { Part, Order } from "./types.ts";

const screw = { key: "screw", name: "Screw", category: "Fixings", mpn: "", unit: "", pack: 100, material: "", bare_board: false, do_not_order_before: null } as unknown as Part;
const part = { name: "Screw", category: "Fixings", mpn: "", unit: "", pack: "100", gate: "" };
const job = { key: "job", name: "Job", stage: "Rig", kind: null, hold: "", file: "", quantity: 2, after: ["a"], parts: { screw: 4 }, needs: { tape: 1 }, steps: [{ text: "Do it.", done: false }] } as unknown as Order;
const order = { name: "Job", stage: "Rig", hold: "", comments: "", file: "", quantity: "2", steps: "Do it." };
const row = (part: string, quantity: string, used = true) => ({ part, quantity, used });

test("numbers are read, and anything else is asked back", () => {
  assert.equal(readNumber(" 1,200.5 ", "it"), 1200.5);
  for (const bad of ["", "two", "-1", "1e3"]) assert.throws(() => readNumber(bad, "the pack size"), (e) => String(e).includes("the pack size"));
});

test("only what differs in a part is sent", () => {
  assert.deepEqual(changedPart(screw, "", part), []);
  assert.deepEqual(changedPart(screw, "", { ...part, pack: "50", mpn: "M3" }), [{ do: "change_part", part: "screw", mpn: "M3", pack: 50 }]);
  assert.deepEqual(changedPart(screw, "WO-001 Ask", { ...part, gate: "" }), [{ do: "change_part", part: "screw", do_not_order_before: null }]);
  assert.throws(() => changedPart(screw, "", { ...part, pack: "seven" }));
});

test("the material of filament and a bare board are set and taken away", () => {
  const form = { ...part, material: "" };
  assert.deepEqual(changedPart(screw, "", form), []);
  assert.deepEqual(changedPart(screw, "", { ...form, material: " PLA " }), [{ do: "change_part", part: "screw", material: "PLA" }]);
  assert.deepEqual(changedPart({ ...screw, material: "PLA" }, "", form), [{ do: "change_part", part: "screw", material: "" }]);
  assert.deepEqual(changedPart(screw, "", { ...form, bare_board: "on" }), [{ do: "change_part", part: "screw", bare_board: true }]);
  assert.deepEqual(changedPart({ ...screw, bare_board: true }, "", form), [{ do: "change_part", part: "screw", bare_board: false }]);
  assert.deepEqual(changedPart({ ...screw, bare_board: true }, "", part), [], "a form without the box says nothing about it");
});

test("a new part goes to the orders that are filled in", () => {
  const form = { ...part, name: " Nut ", price: "£1.50", shop: "", url: "", comments: " See **#8** " };
  const [edit] = newPart(form, [{ order: "WO-002", quantity: "3" }, { order: "", quantity: "" }]);
  assert.ok(edit?.do === "add_part");
  assert.deepEqual([edit.name, edit.price, edit.comments, edit.orders], ["Nut", 1.5, "See **#8**", [{ order: "WO-002", quantity: 3 }]]);
  assert.deepEqual(newPart({ ...form, name: "" }, []), []);
  assert.throws(() => newPart(form, [{ order: "WO-002", quantity: "" }]));
});

test("an order's parts: changed, taken out, added", () => {
  const name = (k: string) => k;
  assert.deepEqual(orderParts(job, name, [row("screw", "4"), row("tape", "1", false), row("", "")]), []);
  assert.deepEqual(orderParts(job, name, [row("screw", "5"), row("glue", "1", false)]), [
    { do: "set_order_parts", order: "job", parts: [{ part: "tape", quantity: 0 }, { part: "screw", quantity: 5, used_up: true }, { part: "glue", quantity: 1, used_up: false }] },
  ]);
  assert.throws(() => orderParts(job, name, [row("screw", "5"), row("screw", "1")]));
});

test("only what differs in an order is sent", () => {
  assert.deepEqual(changedOrder(job, ["WO-001 A"], order, ["WO-001 A", ""]), []);
  assert.deepEqual(changedOrder(job, ["WO-001 A"], { ...order, steps: "Do it.\n\n Check it. ", stage: "Panels" }, []), [
    { do: "change_order", order: "job", stage: "Panels", after: [], steps: ["Do it.", "Check it."] },
  ]);
});

test("the kind of an order can be set and taken away", () => {
  const change = (o: Order, kind: string) => changedOrder(o, ["WO-001 A"], { ...order, kind }, ["WO-001 A"]);
  assert.deepEqual(change(job, ""), []);
  assert.deepEqual(change(job, "print"), [{ do: "change_order", order: "job", kind: "print" }]);
  assert.deepEqual(change({ ...job, kind: "print" }, ""), [{ do: "change_order", order: "job", kind: null }]);
  assert.deepEqual(newOrder({ ...order, makes: "", comments: "", kind: "check" }, [], []).map((e) => "kind" in e && e.kind), ["check"]);
});

test("a new order makes a new part only when told so", () => {
  const form = { ...order, name: "Bracket", makes: "A bracket", quantity: "2" };
  assert.deepEqual(newOrder(form, [], []).map((e) => e.do), ["add_order"]);
  assert.deepEqual(newOrder({ ...form, fresh: "on" }, [], []).map((e) => e.do), ["add_part", "add_order"]);
});

test("a part is retired with or without another in its place", () => {
  assert.deepEqual(retirement(screw, { how: "gone", by: "Bolt" }), [{ do: "retire_part", part: "screw" }]);
  assert.deepEqual(retirement(screw, { how: "replaced", by: "Bolt", each: "2" }), [{ do: "retire_part", part: "screw", replaced_by: "Bolt", each: 2 }]);
  assert.deepEqual(retirement(screw, { how: "replaced", by: "" }), []);
});

test("what a part fits on a board is a line each, with the footprint at the end", () => {
  const fits = [{ value: "3.9 1%", footprint: "R:R_0805" }, { footprint: "J:Plug" }];
  const form = { ...part, material: "", fits: "3.9 1% R:R_0805\n\n J:Plug " };
  assert.deepEqual(changedPart(screw, "", form), [{ do: "change_part", part: "screw", fits }]);
  assert.deepEqual(changedPart({ ...screw, fits }, "", form), [], "nothing differs");
  assert.deepEqual(changedPart({ ...screw, fits }, "", { ...form, fits: "" }), [{ do: "change_part", part: "screw", fits: [] }]);
  assert.throws(() => changedPart(screw, "", { ...form, fits: "10k" }), /footprint at the end/);
});

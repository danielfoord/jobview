import assert from "node:assert/strict";
import test from "node:test";
import { changedOrder, changedPart, newOrder, newPart, orderParts, readNumber, retirement } from "./edits.ts";
import type { Item, Order } from "./types.ts";

const screw = { key: "screw", name: "Screw", category: "Fixings", mpn: "", unit: "", pack: 100, note: "", issue: 7, gate: null } as unknown as Item;
const part = { name: "Screw", category: "Fixings", mpn: "", unit: "", pack: "100", note: "", issue: "7", gate: "" };
const job = { key: "job", name: "Job", stage: "Rig", issue: null, hold: "", note: "", source: "", qty: 2, after: ["a"], parts: { screw: 4 }, needs: { tape: 1 }, steps: ["Do it."] } as unknown as Order;
const order = { name: "Job", stage: "Rig", issue: "", hold: "", note: "", file: "", quantity: "2", steps: "Do it." };
const row = (part: string, quantity: string, used = true) => ({ part, quantity, used });

test("numbers are read, and anything else is asked back", () => {
  assert.equal(readNumber(" 1,200.5 ", "it"), 1200.5);
  for (const bad of ["", "two", "-1", "1e3"]) assert.throws(() => readNumber(bad, "the pack size"), (e) => String(e).includes("the pack size"));
});

test("only what differs in a part is sent", () => {
  assert.deepEqual(changedPart(screw, "", part), []);
  assert.deepEqual(changedPart(screw, "", { ...part, pack: "50", issue: "" }), [{ do: "change_part", part: "screw", pack: 50, issue: null }]);
  assert.deepEqual(changedPart(screw, "WO-001 Ask", { ...part, gate: "" }), [{ do: "change_part", part: "screw", do_not_order_before: null }]);
  assert.throws(() => changedPart(screw, "", { ...part, issue: "seven" }));
});

test("a new part goes to the orders that are filled in", () => {
  const form = { ...part, name: " Nut ", price: "£1.50", shop: "", url: "", issue: "#8" };
  const [edit] = newPart(form, [{ order: "WO-002", quantity: "3" }, { order: "", quantity: "" }]);
  assert.ok(edit?.do === "add_part");
  assert.deepEqual([edit.name, edit.price, edit.issue, edit.orders], ["Nut", 1.5, 8, [{ order: "WO-002", quantity: 3 }]]);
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

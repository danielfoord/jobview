import assert from "node:assert/strict";
import { test } from "node:test";
import { amount, day, html, money, orderNumber, plural, readMoney, sum, today } from "./format.ts";

test("money", () => {
  assert.equal(money(5277.5), "£5,277.50");
  assert.equal(money(0.21), "£0.21");
  assert.equal(money(0.2892), "£0.289");
  assert.equal(money(0), "£0.00");
});

test("a sum with something missing never looks complete", () => {
  assert.equal(sum(12, ""), "£12.00");
  assert.equal(sum(0, ""), "£0.00");
  assert.equal(sum(12, "3 without a price"), "at least £12.00 + 3 without a price");
  assert.equal(sum(0, "3 without a price"), "3 without a price");
});

test("numbers and dates", () => {
  assert.equal(amount(1662, "g"), "1,662 g");
  assert.equal(plural(1, "part"), "1 part");
  assert.equal(plural(0, "part"), "0 parts");
  assert.equal(orderNumber(7), "WO-007");
  assert.equal(day("2027-02-01"), "1 Feb 2027");
  assert.equal(today(new Date(2027, 0, 5, 23, 59)), "2027-01-05");
});

test("typed amounts", () => {
  assert.equal(readMoney(" £1,299.50 "), 1299.5);
  assert.equal(readMoney(".5"), 0.5);
  assert.equal(readMoney(""), null);
  for (const bad of ["12,50", "abc", "-3", "1.2.3", "1e3"]) assert.ok(Number.isNaN(readMoney(bad)), bad);
});

test("html escapes what it is given", () => {
  assert.equal(html`<b title="${'"x"'}">${"<i>"}</b>${[html`<u>${1}</u>`, false, null]}`.text, '<b title="&#34;x&#34;">&#60;i&#62;</b><u>1</u>');
});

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

test("another currency is written as it was quoted", () => {
  assert.equal(money(12.5, "USD"), "US$12.50");
  assert.equal(money(1299, "EUR"), "€1,299.00");
  assert.equal(money(0.0123, "USD"), "US$0.0123");
  assert.equal(money(5.5, "GBP"), "£5.50");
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

test("an amount may have the sign of its own currency only", () => {
  assert.equal(readMoney("$12.50", "USD"), 12.5);
  assert.equal(readMoney("€ 1,200", "EUR"), 1200);
  assert.equal(readMoney("7", "CHF"), 7);
  for (const [text, currency] of [["$5", "GBP"], ["£5", "USD"], ["€5", "USD"]] as const) assert.ok(Number.isNaN(readMoney(text, currency)), `${text} ${currency}`);
});

test("html escapes what it is given", () => {
  assert.equal(html`<b title="${'"x"'}">${"<i>"}</b>${[html`<u>${1}</u>`, false, null]}`.text, '<b title="&#34;x&#34;">&#60;i&#62;</b><u>1</u>');
});

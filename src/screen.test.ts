import assert from "node:assert/strict";
import { test } from "node:test";
import { html } from "./format.ts";
import { about, lookUp, screen } from "./screen.ts";

test("a screen that works is shown as it is", () => {
  const logged: string[] = [];
  assert.equal(screen("Buying", () => html`<p>${"All"}</p>`, (t) => logged.push(t)).text, "<p>All</p>");
  assert.deepEqual(logged, []);
});

test("a screen that fails says what, where and what to do, and logs it", () => {
  const logged: string[] = [];
  const parts = new Map([["lid", "Lid"]]);
  const draw = () => {
    about("Box <1>");
    return html`<p>${lookUp(parts, "part", "lid")} ${lookUp(parts, "part", "screw")}</p>`;
  };
  // In place of the old screen: whoever draws puts exactly this there.
  const { text } = screen("Bill of materials", draw, (t) => logged.push(t));
  assert.match(text, /Bill of materials can't be shown/);
  assert.match(text, /The part “screw” isn&#39;t in the list/);
  assert.match(text, /It stopped at: Box &#60;1&#62;/);
  assert.match(text, /data-history.*data-log.*data-reload/s);
  assert.ok(!text.includes("Lid"), "nothing half drawn");
  assert.equal(logged.length, 1);
  assert.match(logged[0]!, /^Bill of materials can't be shown, at Box <1>\. .*screw/);
});

test("where one screen stopped isn't said of the next", () => {
  const fail = () => screen("What's next", () => { throw "No"; }, () => {}).text;
  about("Lid");
  assert.ok(!fail().includes("It stopped at"));
});

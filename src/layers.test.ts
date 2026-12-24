import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, normalize } from "node:path";
import { test } from "node:test";

const here = import.meta.dirname;
const files = readdirSync(here, { recursive: true }).map((f) => normalize(String(f))).filter((f) => f.endsWith(".ts") && !f.endsWith(".test.ts"));
/** What each file takes from the others. Types don't count: they are gone when it runs. */
const takes = new Map(files.map((f) => {
  const text = readFileSync(join(here, f), "utf8");
  return [f, [...text.matchAll(/^import (?!type )(?:.* from )?"(\..*?\.ts)";/gm)].map((m) => normalize(join(dirname(f), m[1]!)))];
}));

test("no two files need each other", () => {
  const done = new Set<string>();
  const follow = (f: string, way: string[]): void => {
    assert.ok(!way.includes(f), [...way.slice(way.indexOf(f)), f].join(" needs "));
    if (done.has(f)) return;
    for (const other of takes.get(f)!) follow(other, [...way, f]);
    done.add(f);
  };
  files.forEach((f) => follow(f, []));
});

test("pages only show, and change nothing", () => {
  const reach = (f: string, all = new Set<string>()): Set<string> => {
    for (const other of takes.get(f)!) if (!all.has(other)) reach(other, all.add(other));
    return all;
  };
  const pages = files.filter((f) => dirname(f) === "pages");
  assert.ok(pages.length > 5);
  for (const page of [...pages, "pieces.ts"]) for (const not of ["act.ts", "draw.ts", "input.ts", "commands.ts", "session.ts"]) assert.ok(!reach(page).has(not), `${page} needs ${not}`);
});

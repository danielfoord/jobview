import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { markdown } from "./markdown.ts";

const all = (text: string) => markdown(text).text;

/** The text as a reader sees it, line by line. */
function seen(html: string): string {
  const names: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"' };
  const text = html.replace(/<br>\n?/g, "\n").replace(/<\/p>\n<p>/g, "\n\n").replace(/<\/?p>/g, "").replace(/<a [^>]*>|<\/a>/g, "");
  assert.ok(!text.includes("<"), `only paragraphs, line breaks and links: ${text}`);
  return text.replace(/&(\w+);/g, (_, n: string) => names[n]!).replaceAll("\u00a0", " ").trimEnd();
}

test("notes from before look the same", () => {
  const notes: [string, string][] = JSON.parse(readFileSync(new URL("../src-tauri/tests/notes.json", import.meta.url), "utf8"));
  assert.ok(notes.length > 9);
  for (const [plain, written] of notes) {
    // Every further empty line is a paragraph of its own with nothing in it.
    const gaps = seen(all(written)).replace(/\n\n(?: \n\n)+/g, (g) => "\n".repeat(g.split(" ").length + 1));
    const lines = plain.replaceAll("\r\n", "\n").replaceAll("\t", "    ").split("\n").map((l) => l.trimEnd()).join("\n");
    assert.equal(gaps, lines);
  }
});

test("Markdown is shown, with line breaks as written", () => {
  assert.equal(all("**M3** screws\nnot M4"), "<p><strong>M3</strong> screws<br>\nnot M4</p>\n");
  assert.match(all("- one\n- two"), /<ul>\n<li>one<\/li>/);
  assert.match(all("[#111](https://example.com/issues/111)"), /<a href="https:\/\/example.com\/issues\/111">#111<\/a>/);
  assert.match(all("Ask <me@example.com> or see https://example.com/a_b"), /mailto:me@example.com.*href="https:\/\/example.com\/a_b"/);
});

test("a script, a tag, a picture or an odd link does nothing", () => {
  for (const bad of [
    "<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "a <b onclick=alert(1)>b</b>", "<svg/onload=alert(1)>", "<!-- x -->",
    "[x](javascript:alert(1))", "[x](JaVaScRiPt:alert(1))", "[x](java&#115;cript:alert(1))", "<javascript:alert(1)>", "[x]: javascript:alert(1)\n\n[x]",
    "[x](data:text/html,<script>alert(1)</script>)", "[x](data:image/svg+xml;base64,AAAA)", "[x](file:///etc/passwd)", "[x](http://example.com)", "[x](//example.com)", "[x](/start)", "[x](#top)", "[x](ext:a)",
    "![x](https://example.com/x.png \"t\")", "![x](data:image/png;base64,AAAA)", "[x](https://example.com \"\\\" onmouseover=alert(1) \\\"\")", "```\"><script>\nx\n```",
  ]) {
    const tags = all(bad).match(/<[a-z][^>]*>/gi) ?? [];
    for (const tag of tags) assert.match(tag, /^<(p|br|strong|em|pre|code( class="[^"<>]*")?|a href="(https|mailto):[^"]*"( title="[^"]*")?)>$/, `${bad} gives ${tag}`);
  }
});

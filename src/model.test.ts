import assert from "node:assert/strict";
import { test } from "node:test";
import { type Tree, named, readModel } from "./model.ts";

const node = (name: string, ...children: Tree[]): Tree => ({ name, children, instances: [] });

test("a part's name stands for the whole name first, then for the start of longer ones", () => {
  const panel = node("panel", node("wheel black"), node("Frame"), node("frame petg"), node("knob A white", node("knob A white 1")), node("knobs"));
  const names = (...parts: string[]) => [...named(panel, parts)].map((n) => n.name);
  assert.deepEqual(names("frame"), ["Frame"]);
  assert.deepEqual(names("knob", "wheel"), ["knob A white", "wheel black"]);
  assert.deepEqual(names("dial"), []);
});

test("a packed model is read back", () => {
  const head = { units: "mm", tree: node("x"), shells: [{ color: [1, 0, 0], positions: [0, 3], normals: [12, 3], indices: [24, 3], colors: null, edges: [36, 0] }] };
  const json = new TextEncoder().encode(JSON.stringify(head));
  const blob = 8 + Math.ceil(json.length / 4) * 4;
  const buffer = new ArrayBuffer(blob + 36);
  new Uint8Array(buffer).set([...new TextEncoder().encode("STPV")]);
  new DataView(buffer).setUint32(4, json.length, true);
  new Uint8Array(buffer).set(json, 8);
  new Float32Array(buffer, blob, 6).set([1, 2, 3, 0, 0, 1]);
  new Uint32Array(buffer, blob + 24, 3).set([0, 0, 0]);
  const m = readModel(buffer);
  assert.deepEqual([...m.shells[0]!.positions, ...m.shells[0]!.normals], [1, 2, 3, 0, 0, 1]);
  assert.equal(m.shells[0]!.colors, null);
  assert.throws(() => readModel(new ArrayBuffer(16)));
});

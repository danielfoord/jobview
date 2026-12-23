// Reads what StepView's loader packs: github.com/danielfoord/stepview, src-tauri/loader/src/step/pack.rs.

type Range = [offset: number, length: number];

export interface Tree {
  name: string;
  children: Tree[];
  instances: { shell: number; name: string; matrix: number[] }[];
}

export interface Shell {
  color: [number, number, number] | null;
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  /** Red, green and blue of each corner, if the shell has several colours. */
  colors: Uint8Array | null;
  edges: Float32Array;
}

export interface Model {
  units: string | null;
  tree: Tree;
  shells: Shell[];
}

export function readModel(buffer: ArrayBuffer): Model {
  const start = new Uint8Array(buffer, 0, 4);
  if (String.fromCharCode(...start) !== "STPV") throw new Error("That isn't a model.");
  const length = new DataView(buffer).getUint32(4, true);
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 8, length)));
  const blob = 8 + Math.ceil(length / 4) * 4;
  const floats = ([at, n]: Range) => new Float32Array(buffer, blob + at, n);
  const shells = header.shells.map((s: Record<string, Range> & { color: Shell["color"] }) => ({
    color: s.color,
    positions: floats(s.positions!),
    normals: floats(s.normals!),
    indices: new Uint32Array(buffer, blob + s.indices![0], s.indices![1]),
    colors: s.colors ? new Uint8Array(buffer, blob + s.colors[0], s.colors[1]) : null,
    edges: floats(s.edges!),
  }));
  return { units: header.units, tree: header.tree, shells };
}

/**
 * The nodes that `parts` stand for: those called exactly that, or else those whose name starts with it.
 * StepView goes by the same rule when it gets a link (src/tree-search.ts there).
 */
export function named(root: Tree, parts: string[]): Set<Tree> {
  const low = (text: string) => text.trim().toLowerCase();
  const find = (node: Tree, fits: (name: string) => boolean): Tree[] => (fits(low(node.name)) ? [node] : node.children.flatMap((c) => find(c, fits)));
  return new Set(
    parts.flatMap((p) => {
      const exact = find(root, (n) => n === low(p));
      return exact.length ? exact : find(root, (n) => n.startsWith(`${low(p)} `));
    }),
  );
}

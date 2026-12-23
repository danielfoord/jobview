// Small pictures of parts, made once from their model files and then kept.
import * as api from "./api.ts";
import type { Item, ModelFile } from "./types.ts";
import { Viewer } from "./viewer.ts";

const KEEP = "thumb:";
let viewer: Viewer | null = null;
const queue: { item: string; n: number; m: ModelFile }[] = [];
const failed = new Set<string>();
let busy = false;
/** The 3D view that is loading goes first. */
let before: Promise<unknown> = Promise.resolve();
export const after = (loading: Promise<unknown>) => void (before = loading.catch(() => {}));

const about = (m: ModelFile) => `${KEEP}${m.path}|${m.parts.join("|")}|`;

/** The picture of a part: of its first model file that is there. */
function first(i: Item): { n: number; m: ModelFile } | null {
  const n = i.models.findIndex((m) => m.path && !m.flat);
  return n < 0 ? null : { n, m: i.models[n]! };
}

function put(box: Element, url: string): void {
  const img = document.createElement("img");
  img.src = url;
  img.alt = "";
  box.replaceChildren(img);
}

async function work(done: (item: string) => void): Promise<void> {
  if (busy) return;
  busy = true;
  await before;
  for (let next = queue.shift(); next; next = queue.shift()) {
    const { item, n, m } = next;
    await before;
    try {
      const model = await api.model(item, n, m);
      viewer ??= new Viewer();
      const url = viewer.picture(model, m.parts, 144, 112);
      // Pictures of older versions of the file.
      for (const key of Object.keys(localStorage)) if (key.startsWith(about(m))) localStorage.removeItem(key);
      localStorage.setItem(about(m) + m.version, url);
      done(item);
    } catch (e) {
      failed.add(about(m) + m.version);
      console.warn(`No picture of ${m.name}: ${e}`);
    }
  }
  busy = false;
}

let seen: IntersectionObserver | null = null;

/** Fills the `data-thumb` boxes on the page, starting with those in sight. */
export function fillThumbs(items: Map<string, Item>): void {
  const show = (key: string) => {
    const f = first(items.get(key)!);
    const url = f && localStorage.getItem(about(f.m) + f.m.version);
    if (url) document.querySelectorAll(`[data-thumb="${CSS.escape(key)}"]`).forEach((box) => put(box, url));
    return !!url;
  };
  queue.length = 0;
  seen?.disconnect();
  seen = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      seen!.unobserve(e.target);
      const item = (e.target as HTMLElement).dataset.thumb!;
      const f = first(items.get(item)!);
      if (f && !failed.has(about(f.m) + f.m.version) && !queue.some((q) => q.item === item)) queue.push({ item, ...f });
    }
    void work(show);
  });
  for (const box of document.querySelectorAll<HTMLElement>("[data-thumb]")) if (!show(box.dataset.thumb!)) seen.observe(box);
}

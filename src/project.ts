// The project as it was last read, and finding things in it.

import { lookUp } from "./screen.ts";
import type { Design, Order, Part, State } from "./types.ts";

export const project = {
  /** Not there until one is open. */
  state: undefined as unknown as State,
  parts: new Map<string, Part>(),
  orders: new Map<string, Order>(),
  /** By the keys of their parts. */
  designs: new Map<string, Design>(),
};

export const partOf = (key: string) => lookUp(project.parts, "part", key);
export const orderOf = (key: string) => lookUp(project.orders, "works order", key);
export const makers = (key: string) => [...project.orders.values()].filter((o) => o.makes === key);

/** It was read again, or changed. */
export function take(s: State): void {
  project.state = s;
  project.parts = new Map(s.parts.map((i) => [i.key, i]));
  project.orders = new Map(s.orders.map((o) => [o.key, o]));
  project.designs = new Map(s.designs.map((d) => [d.part, d]));
}

// What the user is looking at, and what they have chosen or ticked. Nothing of it is stored in the project.

import { project } from "./project.ts";

export const ui = {
  page: "next",
  /** The works order that is showing. */
  openOrder: null as string | null,
  /** The part whose design is showing. */
  openDesign: null as string | null,
  /** The part in the panel at the side. */
  selected: null as string | null,
  /** Which of its rows is meant, if the part is in several places. */
  spot: null as string | null,
  search: "",
  byShop: false,
  /** Which of a part's sources is in the form, or a new one. The first if none was chosen. */
  editing: null as { part: string; source: number | "new" } | null,
  /** The part that gets a note on what was searched. */
  searching: null as string | null,
  /** The comments that are being written, and what they were. */
  commenting: null as { of: { order: string } | { part: string }; was: string; text: string } | null,
  /**
   * What is being written in a design: why an option is chosen, a requirement, or why a revision is sent back, which has its number as the key. A new
   * requirement has no key. How the trial piece went has `trial`, with the outcome as `chosen` and what was measured by the key of each assumption.
   */
  designing: null as { part: string; key: string; chosen: string; text: string; source: string; measured?: Record<string, string> } | null,
  /** Which file of a revision is in its 3D view. The first model if none was chosen. */
  looking: null as string | null,
  /** Asked once whether to remove this model file. */
  removing: null as string | null,
};

/** Where the user came from. */
export const past: { page: string; openOrder: string | null; openDesign: string | null; selected: string | null }[] = [];
export const filter: Record<string, string> = { orders: "all", kind: "all", buying: "buy" };

/** What is folded out in the bill of materials. */
export const open = new Set<string>();

/** Closed by hand during a search, which opens everything it finds. */
export const shut = new Set<string>();

/** Ticked to be recorded as bought together. */
export const basket = new Set<string>();

/** Which of its model files each part shows. */
export const chosen = new Map<string, number>();

/** Whether the search finds it. */
export const found = (...text: string[]) => text.join(" ").toLowerCase().includes(ui.search.trim().toLowerCase());

/** The works orders whose missing parts are listed. */
export const opened = new Set<string>();

/** The details have a fixed place beside these lists. */
export const docked = () => ui.page === "buying" || ui.page === "bom";

/** The part that commands are about. */
export const current = () => ui.selected ?? (ui.page === "orders" && ui.openOrder ? project.orders.get(ui.openOrder)?.makes : ui.page === "designs" ? ui.openDesign : null) ?? null;

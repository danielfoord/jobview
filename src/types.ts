// The shapes that src-tauri/src/store.rs sends.

export type Status = "waiting" | "ready" | "started" | "done";

export type Wait =
  | { kind: "order"; order: string }
  | { kind: "part"; item: string; short: number; coming: number }
  | { kind: "hold"; text: string }
  | { kind: "missing"; key: string };

export interface Item {
  key: string;
  name: string;
  made: boolean;
  trial: boolean;
  shared: boolean;
  category: string;
  mpn: string;
  unit: string;
  pack: number;
  price: number | null;
  price_date: string;
  supplier: string;
  url: string;
  note: string;
  issue: number | null;
  gate: string | null;
  needed: number;
  bought: number;
  arrived: number;
  free: number;
  packs_to_buy: number;
  released: boolean;
  cost: { known: number; unpriced: number; foreign: number; undesigned: number };
  dropped: boolean;
  models: ModelFile[];
  /** Not needed any more, or replaced. */
  retired?: boolean;
  replaced_by?: string;
  /** The first is the one it is bought from: shop, link, date and price above are its own, the price only if in pounds. */
  sources: Source[];
  /** Null for what is made. */
  sourcing: "found" | "no_link" | "no_shop" | "nothing_found" | null;
  searched: { note: string; on: string } | null;
  /** Still to buy, without a shop or a link. */
  no_source: boolean;
}

export interface Source {
  /** 0 for the one that came with the parts list. */
  id: number;
  shop: string;
  url: string;
  price: number | null;
  currency: string;
  checked_on: string;
}

/** A source as the user gives it. */
export type Quote = Pick<Source, "shop" | "url" | "price" | "currency">;

export interface ModelFile {
  /** Of a file the user added. */
  id: number | null;
  name: string;
  parts: string[];
  /** Null if the file isn't there. */
  path: string | null;
  version: string;
}

export interface Order {
  key: string;
  item: string | null;
  qty: number;
  name: string;
  stage: string;
  issue: number | null;
  hold: string;
  note: string;
  source: string;
  after: string[];
  parts: Record<string, number>;
  needs: Record<string, number>;
  steps: string[];
  number: number;
  status: Status;
  started_on: string | null;
  done_on: string | null;
  my_note: string;
  ticked: boolean[];
  waits: Wait[];
  /** Parts still to buy without a source. */
  no_source: string[];
  dropped: boolean;
}

export interface Purchase {
  id: number;
  item: string;
  qty: number;
  paid: number | null;
  supplier: string;
  ordered_on: string;
  arrived_on: string | null;
}

export interface State {
  name: string;
  root: string;
  tracker: string;
  commit: string;
  folder: string | null;
  stages: string[];
  items: Item[];
  lines: { parent: string; child: string; qty: number }[];
  orders: Order[];
  purchases: Purchase[];
  /** Parts still to buy without a source. */
  no_source: number;
  money: { spent: number; paid_unknown: number; to_spend: number; unpriced: number; foreign: number; undesigned: number; spent_complete: boolean; to_spend_complete: boolean };
  problems: Problem[];
  offer: Offer | null;
}

/** Something that is wrong with the list. */
export interface Problem {
  text: string;
  todo: string;
  item: string | null;
  order: string | null;
}

/** What a newer built-in plan would change. */
export interface Offer {
  commit: string;
  refused: boolean;
  differs: Differs[];
}

export interface Differs {
  kind: "part" | "order" | "line";
  name: string;
  how: "added" | "changed" | "removed";
  detail: string;
  /** Stays as it is: the user changed it too. */
  kept: boolean;
}

/** A change in the history. */
export interface Entry {
  id: number;
  at: string;
  by: "app" | "mcp" | "update" | "restore";
  what: string;
  differs: Differs[];
}

export interface Bought {
  item: string;
  packs: number;
  paid: number | null;
  supplier: string;
}

export type Change =
  | { do: "start" | "finish" | "reopen"; order: string }
  | { do: "step"; order: string; step: string; done: boolean }
  | { do: "note"; order: string; text: string }
  | { do: "price"; item: string; price: number | null; supplier: string; url: string }
  | { do: "source"; item: string; id: number | null; quote: Quote; first?: boolean }
  | { do: "remove_source" | "prefer_source"; item: string; id: number }
  | { do: "searched"; item: string; note: string | null }
  | { do: "buy"; lines: Bought[]; date: string; arrived: boolean }
  | { do: "arrive"; ids: number[]; date: string }
  | { do: "unbuy"; id: number }
  | { do: "folder"; path: string }
  | { do: "add_model"; item: string; path: string }
  | { do: "remove_model"; id: number }
  | { do: "plan"; take: boolean }
  | { do: "restore"; before: number }
  | { do: "edit"; edits: Edit[] };

export interface Need {
  part: string;
  /** For all that the order makes. 0 takes the part out. */
  quantity: number;
  used_up?: boolean;
}

/** Changes to the list itself: src-tauri/src/store/edit.rs. What is left out stays as it is. */
export type Edit =
  | {
      do: "add_part"; name: string; made?: boolean; category: string; mpn?: string; unit?: string; pack?: number; note?: string; issue?: number | null; do_not_order_before?: string | null;
      price?: number | null; shop?: string; url?: string; orders?: { order: string; quantity: number }[];
    }
  | { do: "change_part"; part: string; name?: string; category?: string; mpn?: string; unit?: string; pack?: number; note?: string; issue?: number | null; do_not_order_before?: string | null }
  | { do: "retire_part"; part: string; replaced_by?: string; each?: number }
  | { do: "bring_back_part"; part: string }
  | { do: "set_order_parts"; order: string; parts: Need[] }
  | {
      do: "add_order"; name: string; stage: string; makes?: string | null; quantity?: number | null; issue?: number | null; hold?: string; plan_note?: string; file?: string; after?: string[];
      steps: string[]; parts?: Need[];
    }
  | { do: "change_order"; order: string; name?: string; stage?: string; quantity?: number; issue?: number | null; hold?: string; plan_note?: string; file?: string; after?: string[]; steps?: string[] }
  | { do: "remove_order"; order: string }
  | { do: "replace_model"; part: string; model: number | string; path: string }
  | { do: "remove_model"; part: string; model: number | string };

/** What a change would do. */
export interface Preview {
  state: State;
  says: string[];
  doubts: string[];
}

export interface Backup {
  state: "checking" | "off" | "empty" | "saved" | "found" | "failed";
  folder: string | null;
  usual: string | null;
  at: string | null;
  holds: { done: number; started: number; purchases: number; prices: number; models: number } | null;
  fresh: boolean;
  versions: string[];
  error: string | null;
  uploaded: boolean | null;
  upload_error: string | null;
  google: boolean;
  damaged: string | null;
}

/** The project's folder and its repository: src-tauri/src/repo.rs */
export interface Repo {
  state: "no_folder" | "no_git" | "not_git" | "local" | "connected";
  folder: string | null;
  /** `owner/name`, if it is on GitHub. */
  repo: string | null;
  branch: string | null;
  behind: number;
  /** How many commits there are since the plan, or null if the plan's isn't in the repository. */
  newer: number | null;
  /** The newest of those. */
  commits: { id: string; on: string; subject: string }[];
  error: string | null;
}

/** How Claude Code stands: src-tauri/src/claude.rs */
export interface Claude {
  state: "missing" | "unsettled" | "off" | "on" | "other";
  command: string | null;
  by_hand: string;
}

export type BackupAction = { do: "now" | "keep" | "usual" | "off" | "google" | "google_sign_out" } | { do: "google_client"; path: string } | { do: "restore"; version: string | null } | { do: "folder"; path: string };

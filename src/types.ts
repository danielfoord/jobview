// The shapes that src-tauri/src/store.rs sends.

export type Status = "waiting" | "ready" | "started" | "done";

export type Kind = "decide" | "design" | "print" | "solder" | "assemble" | "check";

export type Wait =
  | { kind: "order"; order: string }
  | { kind: "part"; part: string; short: number; coming: number }
  | { kind: "hold"; text: string }
  /** The design of the part that it makes isn't approved. */
  | { kind: "design"; part: string }
  /** The first one that is made isn't measured yet. */
  | { kind: "trial"; part: string }
  | { kind: "missing"; key: string };

export interface Part {
  key: string;
  name: string;
  made: boolean;
  trial: boolean;
  shared: boolean;
  /** Of filament, such as PLA. */
  material: string;
  /** A circuit board without its components. */
  bare_board: boolean;
  /** Which components on a circuit board it is, if they have no part number there. Left out if none. */
  fits?: Fit[];
  /** Of a circuit board: what is soldered to it. */
  on_board: OnBoard[] | null;
  category: string;
  mpn: string;
  unit: string;
  pack: number;
  price: number | null;
  price_date: string;
  shop: string;
  url: string;
  /** In Markdown. */
  comments: string;
  /** The works order that has to be done first. */
  do_not_order_before: string | null;
  needed: number;
  bought: number;
  arrived: number;
  free: number;
  packs_to_buy: number;
  released: boolean;
  cost: { known: number; unpriced: number; foreign: number; undesigned: number };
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
  /** From what it says, so another once it is changed. */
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
  /** The KiCad file that BoardView can open for it. */
  board: string | null;
  /** A KiCad file has no shape to show. */
  flat: boolean;
  /** The part is printed from it. */
  print: boolean;
}

export interface Order {
  key: string;
  /** The part it makes. */
  makes: string | null;
  quantity: number;
  name: string;
  stage: string;
  /** Null if nobody said, or if none fits. */
  kind: Kind | null;
  hold: string;
  file: string;
  /** In Markdown. */
  comments: string;
  after: string[];
  parts: Record<string, number>;
  needs: Record<string, number>;
  steps: { text: string; done: boolean }[];
  number: number;
  status: Status;
  started_on: string | null;
  done_on: string | null;
  waits: Wait[];
  /** Parts still to buy without a source. */
  no_source: string[];
  /** Its file, if that is a KiCad file and is there. */
  board: string | null;
  /** The same for a print file. */
  print: string | null;
}

/** How far a design is. */
export type Phase = "requirements" | "research" | "decisions" | "model" | "checks" | "review" | "trial" | "released";

/** What a part's design is based on: src-tauri/domain/src/designing.rs. */
export interface Design {
  /** The key of the part. */
  part: string;
  requirements: Requirement[];
  findings: Finding[];
  decisions: Decision[];
  /** The newest last. */
  revisions: Revision[];
  phase: Phase;
  /** What the phase still needs, in words. */
  missing: string[];
  /** The keys of the requirements without a source. */
  assumptions: string[];
  /** The keys of the open questions that have options. */
  to_settle: string[];
  not_known: string[];
  /** The files that aren't as they were in the newest revision, or are gone. */
  changed: string[];
  /** What has to be tested on the newest revision. */
  checks: Check[];
  /** The number of the revision that waits for the user. */
  to_review: number | null;
  /** The number of the revision that waits for its trial piece. */
  to_try: number | null;
}

/** A test of the newest revision: src-tauri/domain/src/check.rs. */
export interface Check {
  test: string;
  /** What holds if it passes. */
  about: string;
  /** Not there until somebody has tested it. */
  outcome?: "passed" | "failed" | "assumed";
  by?: "jobview" | "claude";
  says?: string;
  /** What JobView found, if it is assumed all the same. */
  despite?: string;
}

/** A version of the design files: src-tauri/domain/src/revision.rs. */
export interface Revision {
  number: number;
  made_on: string;
  what: string;
  /** Not there while it waits for the user. */
  verdict?: "approved" | "sent_back";
  reviewed_on?: string;
  comment: string;
  files: { file: string; digest: string }[];
  /** What came of the first one that was made. Not there until somebody says. */
  trial?: { outcome: Tried; on: string; says: string };
}

/** `skipped`: the user wants none. */
export type Tried = "passed" | "failed" | "skipped";

/** What to show in a 3D view: one of a part's models by its place, or a file as it was in a revision. */
export type ModelOf = { part: string; n: number } | { part: string; revision: number; file: string };

export interface Requirement {
  key: string;
  text: string;
  source: string;
}

export interface Finding {
  key: string;
  question: string;
  answer: string;
  source: string;
  not_known: boolean;
}

export interface Decision {
  key: string;
  question: string;
  /** The name of an option. Empty while it is open. */
  chosen: string;
  why: string;
  decided_on?: string;
  options: { name: string; about: string }[];
}

export interface Purchase {
  id: number;
  part: string;
  quantity: number;
  paid: number | null;
  shop: string;
  ordered_on: string;
  arrived_on: string | null;
}

export interface State {
  name: string;
  root: string;
  /** Its folder. */
  project: string;
  /** Where the design's files are: the repository that the project is in. */
  design: string;
  stages: string[];
  parts: Part[];
  lines: { parent: string; child: string; quantity: number }[];
  orders: Order[];
  designs: Design[];
  /** What prints are made on, if anybody said. */
  printer: { name: string; size: [number, number, number] } | null;
  purchases: Purchase[];
  /** Parts still to buy without a source. */
  no_source: number;
  money: { spent: number; paid_unknown: number; to_spend: number; unpriced: number; foreign: number; undesigned: number; spent_complete: boolean; to_spend_complete: boolean };
  problems: Problem[];
}

/** Something that is wrong with the list. */
export interface Problem {
  text: string;
  todo: string;
  /** The list is only unfinished, or breaks a rule that it may break. */
  soft: boolean;
  part: string | null;
  order: string | null;
}

/** With no project open. */
export interface Start {
  project: string | null;
  /** Why the last one can't be opened. */
  error: string | null;
  /** The database of an older JobView is there. */
  old: boolean;
  /** The newest first. */
  recent: Recent[];
}

/** What another app asks to be shown, by a `jobview://` link. */
export interface Link {
  project: string;
  name: string;
  /** It is the project that is open. */
  open: boolean;
  /** Their keys. At most one of the two. */
  part: string | null;
  order: string | null;
}

/** A component on a circuit board: its footprint, and its value if that matters. */
export interface Fit {
  value?: string;
  footprint: string;
}

/** Components of a board that are the same part, or that nobody knows and look the same. */
export interface OnBoard {
  references: string[];
  value: string;
  footprint: string;
  mpn: string;
  /** The keys of the parts it can be: one if all is well. */
  parts: string[];
}

/** A project that was open: src-tauri/src/settings.rs */
export interface Recent {
  path: string;
  /** Empty if it isn't known. */
  name: string;
  /** In seconds since 1970. */
  opened: number | null;
}

/** What came over from an older JobView. */
export interface Moved {
  parts: number;
  orders: number;
  purchases: number;
  models: number;
  left_out: string[];
}

/** The project's own repository: src-tauri/src/git.rs */
export interface Git {
  git: boolean;
  repository: boolean;
  branch: string | null;
  remote: string | null;
  changed: { file: string; how: string }[];
  ignored: string[];
  unpushed: number;
  /** Those of them that have nothing of JobView's. A push sends them too. */
  others: number;
}

export interface Commit {
  id: string;
  on: string;
  by: string;
  subject: string;
  pushed: boolean;
}

export interface Bought {
  part: string;
  packs: number;
  paid: number | null;
  shop: string;
}

export type Change =
  | { do: "start" | "finish" | "reopen"; order: string }
  | { do: "step"; order: string; step: string; done: boolean }
  | { do: "price"; part: string; price: number | null; shop: string; url: string }
  | { do: "source"; part: string; id: number | null; quote: Quote; first?: boolean }
  | { do: "remove_source" | "prefer_source"; part: string; id: number }
  | { do: "searched"; part: string; note: string | null }
  | { do: "buy"; lines: Bought[]; date: string; arrived: boolean }
  | { do: "arrive"; ids: number[]; date: string }
  | { do: "unbuy"; id: number }
  | { do: "folder"; path: string }
  | { do: "add_model"; part: string; path: string }
  | { do: "remove_model"; id: number }
  | { do: "edit"; edits: Edit[] }
  | { do: "start_design"; part: string }
  | { do: "design"; part: string; changes: DesignEdit[] }
  | { do: "review"; part: string; revision: number; approved: boolean; comment: string };

/** Those that the window makes: src-tauri/domain/src/changes/designing.rs. What is left out stays as it is. */
export type DesignEdit =
  | { do: "add_requirement"; text: string; source: string }
  | { do: "change_requirement"; requirement: string; text?: string; source?: string }
  | { do: "decide"; decision: string; chosen: string; why: string }
  | { do: "reopen"; decision: string }
  | { do: "record_trial"; outcome: Tried; says: string; measured: { key: string; found: string }[] };

export interface Need {
  part: string;
  /** For all that the order makes. 0 takes the part out. */
  quantity: number;
  used_up?: boolean;
}

/** Changes to the list itself: src-tauri/domain/src/changes. What is left out stays as it is. */
export type Edit =
  | {
      do: "add_part"; name: string; made?: boolean; category: string; mpn?: string; unit?: string; pack?: number; material?: string; bare_board?: boolean; fits?: Fit[]; comments?: string; do_not_order_before?: string | null;
      price?: number | null; shop?: string; url?: string; orders?: { order: string; quantity: number }[];
    }
  | { do: "change_part"; part: string; name?: string; category?: string; mpn?: string; unit?: string; pack?: number; material?: string; bare_board?: boolean; fits?: Fit[]; do_not_order_before?: string | null }
  | { do: "retire_part"; part: string; replaced_by?: string; each?: number }
  | { do: "bring_back_part"; part: string }
  | { do: "set_order_parts"; order: string; parts: Need[] }
  | {
      do: "add_order"; name: string; stage: string; kind?: Kind | null; makes?: string | null; quantity?: number | null; comments?: string; hold?: string; file?: string; after?: string[];
      steps: string[]; parts?: Need[];
    }
  | { do: "change_order"; order: string; name?: string; stage?: string; kind?: Kind | null; quantity?: number; hold?: string; file?: string; after?: string[]; steps?: string[] }
  | { do: "remove_order"; order: string }
  | { do: "set_comments"; order?: string; part?: string; text: string; add?: boolean; was?: string }
  | { do: "replace_model"; part: string; model: number | string; path: string }
  | { do: "remove_model"; part: string; model: number | string };

/** What a change would do. */
export interface Preview {
  state: State;
  says: string[];
  doubts: string[];
}

/** How Claude Code stands: src-tauri/src/claude.rs */
export interface Claude {
  state: "missing" | "unsettled" | "off" | "on" | "other";
  command: string | null;
  by_hand: string;
}

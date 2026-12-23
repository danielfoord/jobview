// The shapes that src-tauri/src/store.rs sends.

export type Status = "waiting" | "ready" | "started" | "done";

export type Wait =
  | { kind: "order"; order: string }
  | { kind: "part"; item: string; short: number; coming: number }
  | { kind: "hold"; text: string };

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
  cost: { known: number; unpriced: number };
  dropped: boolean;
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
  stages: string[];
  items: Item[];
  lines: { parent: string; child: string; qty: number }[];
  orders: Order[];
  purchases: Purchase[];
  money: { spent: number; paid_unknown: number; to_spend: number; unpriced: number };
}

export type Change =
  | { do: "start" | "finish" | "reopen"; order: string }
  | { do: "step"; order: string; step: string; done: boolean }
  | { do: "note"; order: string; text: string }
  | { do: "price"; item: string; price: number | null; supplier: string; url: string }
  | { do: "buy"; item: string; packs: number; paid: number | null; supplier: string; date: string; arrived: boolean }
  | { do: "arrive"; id: number; date: string }
  | { do: "unbuy"; id: number };

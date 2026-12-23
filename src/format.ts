const pounds = new Intl.NumberFormat("en-GB", { style: "currency", currency: "GBP" });
const number = new Intl.NumberFormat("en-GB", { maximumFractionDigits: 2 });
const date = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });

/** Small parts cost fractions of a penny each: those get as many digits as they need. */
export function money(v: number): string {
  return v > 0 && v < 1 && Math.abs(v * 100 - Math.round(v * 100)) > 1e-9 ? `£${v.toFixed(3)}` : pounds.format(v);
}

export function amount(v: number, unit = ""): string {
  return number.format(v) + (unit ? ` ${unit}` : "");
}

export function day(iso: string): string {
  return date.format(new Date(`${iso}T00:00:00Z`));
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${number.format(n)} ${n === 1 ? one : many}`;
}

export function orderNumber(n: number): string {
  return `WO-${String(n).padStart(3, "0")}`;
}

export function today(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

/**
 * A sum of money as people should read it. If anything is missing from it, it is "at least" that much, and what is
 * missing comes with it. So it never looks complete when it isn't.
 */
export function sum(known: number, missing: string): string {
  if (!missing) return money(known);
  return known > 0 ? `at least ${money(known)} + ${missing}` : missing;
}

/** What someone typed as pounds. Null if empty, NaN if it isn't an amount. */
export function readMoney(text: string): number | null {
  const t = text.trim().replace(/^£\s*/, "").replace(/,(?=\d{3}\b)/g, "");
  if (!t) return null;
  return /^\d*\.?\d+$|^\d+\.$/.test(t) ? Number(t) : NaN;
}

export class Html {
  readonly text: string;
  constructor(text: string) {
    this.text = text;
  }
}

export type Value = Html | string | number | false | null | undefined | Value[];

function show(v: Value): string {
  if (Array.isArray(v)) return v.map(show).join("");
  if (v instanceof Html) return v.text;
  if (v === false || v === null || v === undefined) return "";
  return String(v).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

/** Everything put into it is escaped, unless it came from `html` too. */
export function html(parts: TemplateStringsArray, ...values: Value[]): Html {
  return new Html(parts.reduce((all, part, n) => all + show(values[n - 1]) + part));
}

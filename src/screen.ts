// Drawing a part of the window, without ever failing in silence.
import { Html, html } from "./format.ts";

/** What is being drawn, so that an error can say where it was. */
let subject = "";
export function about(name: string): void {
  subject = name;
}

/** What a list has under a key. If it isn't there, the error names it. */
export function lookUp<T>(list: ReadonlyMap<string, T>, what: "part" | "works order", key: string): T {
  const it = list.get(key);
  if (it === undefined) throw new Error(`The ${what} “${key}” isn't in the list.`);
  return it;
}

/**
 * What to show for a screen: what `draw` makes, or else what failed, where, and what to do next. Either way it takes
 * the place of what was there before.
 */
export function screen(name: string, draw: () => Html, log: (text: string) => void): Html {
  subject = "";
  try {
    return draw();
  } catch (e) {
    const text = e instanceof Error ? e.message : String(e);
    const where = subject;
    log(`${name} can't be shown${where && `, at ${where}`}. ${e instanceof Error ? (e.stack ?? text) : text}`);
    return html`<div class="failed" role="alert"><h2>${name} can't be shown</h2>
      <p>${text}</p>${where && html`<p>It stopped at: ${where}</p>`}
      <p class="muted">Nothing is lost, and the other screens still work. If the list was just changed, go back to an earlier version of it in History. The error log has the details for a bug report.</p>
      <p class="actions"><button data-history>History…</button><button data-log>Open the error log</button><button data-reload>Try again</button></p></div>`;
  }
}

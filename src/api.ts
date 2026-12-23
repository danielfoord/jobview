import { invoke, isTauri } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Change, State } from "./types.ts";

/** In a browser, `npm run browser` answers in place of the app. */
async function ask(body: object): Promise<string> {
  const response = await fetch("/rpc", { method: "POST", body: JSON.stringify(body) });
  const text = await response.text();
  if (!response.ok) throw text || "No answer. Is `npm run browser` running?";
  return text;
}

export async function load(): Promise<State> {
  return isTauri() ? invoke("load") : JSON.parse(await ask({ command: "load" }));
}

export async function change(change: Change): Promise<State> {
  return isTauri() ? invoke("change", { change }) : JSON.parse(await ask({ command: "change", change }));
}

/** False if the user closed the dialog. */
export async function exportList(what: string, name: string): Promise<boolean> {
  if (!isTauri()) {
    const link = document.createElement("a");
    link.href = URL.createObjectURL(new Blob([await ask({ command: "export", what })], { type: "text/csv" }));
    link.download = name;
    link.click();
    URL.revokeObjectURL(link.href);
    return true;
  }
  const path = await save({ defaultPath: name, filters: [{ name: "Spreadsheet", extensions: ["csv"] }] });
  if (path) await invoke("export", { what, path });
  return !!path;
}

export function openLink(url: string): void {
  if (isTauri()) void openUrl(url);
  else window.open(url, "_blank", "noopener");
}

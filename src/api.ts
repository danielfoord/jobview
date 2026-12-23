import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { type Model, readModel } from "./model.ts";
import type { Backup, BackupAction, Change, Claude, Edit, Entry, ModelFile, Preview, Repo, State } from "./types.ts";

/** In a browser, `npm run browser` answers in place of the app. */
async function answer(body: object): Promise<Response> {
  const response = await fetch("/rpc", { method: "POST", body: JSON.stringify(body) });
  if (!response.ok) throw (await response.text()) || "No answer. Is `npm run browser` running?";
  return response;
}

const ask = async (body: object) => (await answer(body)).text();
/** A browser doesn't tell where a file is, so there it comes from the address: `?folder=/path&model=/path`. */
const fromAddress = (name: string) => new URLSearchParams(location.search).get(name);

export async function load(): Promise<State> {
  return isTauri() ? invoke("load") : JSON.parse(await ask({ command: "load" }));
}

export async function change(change: Change): Promise<State> {
  return isTauri() ? invoke("change", { change }) : JSON.parse(await ask({ command: "change", change }));
}

/** Every change, the newest first. */
export async function history(): Promise<Entry[]> {
  return isTauri() ? invoke("history") : JSON.parse(await ask({ command: "history" }));
}

/** Writes to the error log. Nobody waits for it, and it never fails. */
export function log(text: string): void {
  console.error(text);
  void (isTauri() ? invoke("log_error", { text }) : ask({ command: "log_error", text })).catch(() => {});
}

export async function showLog(): Promise<void> {
  await (isTauri() ? invoke("show_log") : ask({ command: "show_log" }));
}

/** What these changes to the list would do together. Changes nothing. */
export async function preview(edits: Edit[]): Promise<Preview> {
  const change = { do: "edit", edits };
  return isTauri() ? invoke("preview", { change }) : JSON.parse(await ask({ command: "preview", change }));
}

export async function backup(): Promise<Backup> {
  return isTauri() ? invoke("backup_state") : JSON.parse(await ask({ command: "backup_state" }));
}

/** Gives the number of model files that a restored backup lacked. */
export async function backUp(action: BackupAction): Promise<number> {
  return isTauri() ? invoke("back_up", { action }) : JSON.parse(await ask({ command: "back_up", action }));
}

export async function claude(): Promise<Claude> {
  return isTauri() ? invoke("claude_state") : JSON.parse(await ask({ command: "claude_state" }));
}

/** `look`: asks the server first, which can take a while. */
export async function repo(look: boolean): Promise<Repo> {
  return isTauri() ? invoke("repo_state", { look }) : JSON.parse(await ask({ command: "repo_state", look }));
}

export async function setClaude(on: boolean): Promise<void> {
  await (isTauri() ? invoke("set_claude", { on }) : ask({ command: "set_claude", on }));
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

const read = new Map<string, Promise<Model>>();

/**
 * What is in an item's nth model file, `m`. A big file takes seconds to read and many parts can be in the same one,
 * so the last few are kept.
 */
export function model(item: string, n: number, m: ModelFile): Promise<Model> {
  const key = `${m.path}\n${m.version}`;
  const known = read.get(key) ?? mesh(item, n).then(readModel);
  read.delete(key); // to put it last
  read.set(key, known);
  known.catch(() => read.delete(key));
  if (read.size > 4) read.delete(read.keys().next().value!);
  return known;
}

async function mesh(item: string, n: number): Promise<ArrayBuffer> {
  return isTauri() ? invoke("mesh", { item, n }) : (await answer({ command: "mesh", item, n })).arrayBuffer();
}

export async function showInStepView(item: string, n: number): Promise<void> {
  await (isTauri() ? invoke("show", { item, n }) : ask({ command: "show", item, n }));
}

export async function pickFolder(title: string): Promise<string | null> {
  return isTauri() ? open({ title, directory: true }) : fromAddress("folder");
}

export async function pickModel(title: string): Promise<string | null> {
  return isTauri() ? open({ title, filters: [{ name: "Models", extensions: ["step", "stp", "stl", "3mf", "obj"] }] }) : fromAddress("model");
}

export async function pickClient(title: string): Promise<string | null> {
  return isTauri() ? open({ title, filters: [{ name: "Google client", extensions: ["json"] }] }) : fromAddress("client");
}

/** Calls `drop` with the files dropped on the window. */
export function onDrop(drop: (paths: string[]) => void): void {
  if (isTauri()) void getCurrentWebview().onDragDropEvent((e) => e.payload.type === "drop" && drop(e.payload.paths));
}

/** Calls `run` with the id of what was chosen in the menu bar. */
export function onMenu(run: (id: string) => void): void {
  if (isTauri()) void listen<string>("menu", (e) => run(e.payload));
}

/** Whether the menu bar has the keys. */
export const hasMenu = () => isTauri() && navigator.platform.startsWith("Mac");

/** Calls `run` when another program, such as Claude Code, has changed something. */
export function onChange(run: () => void): void {
  if (isTauri()) void listen("changed", run);
}

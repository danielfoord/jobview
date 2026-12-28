import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { type Model, readModel } from "./model.ts";
import type { Change, Claude, Commit, Edit, Git, Link, ModelOf, Moved, Preview, Start, State } from "./types.ts";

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

/** Which project is open, if one is. */
export async function start(): Promise<Start> {
  return isTauri() ? invoke("start") : JSON.parse(await ask({ command: "start" }));
}

export async function openProject(folder: string): Promise<void> {
  await (isTauri() ? invoke("open_project", { folder }) : ask({ command: "open_project", folder }));
}

export async function newProject(folder: string, name: string, stages: string[]): Promise<void> {
  await (isTauri() ? invoke("new_project", { folder, name, stages }) : ask({ command: "new_project", folder, name, stages }));
}

/** Empties the list of recent projects. The projects stay. */
export async function forgetProjects(): Promise<void> {
  await (isTauri() ? invoke("forget_projects") : ask({ command: "forget_projects" }));
}

/** From the database of an older JobView into this folder. */
export async function moveData(folder: string): Promise<Moved> {
  return isTauri() ? invoke("move_data", { folder }) : JSON.parse(await ask({ command: "move_data", folder }));
}

export async function gitState(): Promise<Git> {
  return isTauri() ? invoke("git_state") : JSON.parse(await ask({ command: "git_state" }));
}

/** The newest first. */
export async function gitLog(): Promise<Commit[]> {
  return isTauri() ? invoke("git_log") : JSON.parse(await ask({ command: "git_log" }));
}

/** `text`: the message, or the address of the remote. */
export async function gitDo(what: "init" | "commit" | "push" | "remote", text: string): Promise<void> {
  await (isTauri() ? invoke("git_do", { what, text }) : ask({ command: "git_do", what, text }));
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

export async function claude(): Promise<Claude> {
  return isTauri() ? invoke("claude_state") : JSON.parse(await ask({ command: "claude_state" }));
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
 * What is in a model file. `key` is another once the file has changed. A big file takes seconds to read and many parts can be in the same one,
 * so the last few are kept.
 */
export function model(of: ModelOf, key: string): Promise<Model> {
  const known = read.get(key) ?? mesh(of).then(readModel);
  read.delete(key); // to put it last
  read.set(key, known);
  known.catch(() => read.delete(key));
  if (read.size > 4) read.delete(read.keys().next().value!);
  return known;
}

async function mesh(of: ModelOf): Promise<ArrayBuffer> {
  return isTauri() ? invoke("mesh", { of }) : (await answer({ command: "mesh", of })).arrayBuffer();
}

export async function showInStepView(of: ModelOf): Promise<void> {
  await (isTauri() ? invoke("show", { of }) : ask({ command: "show", of }));
}

/** Of a part's model, or of a works order. */
export async function showInBoardView(of: { part: string; n: number } | { order: string }): Promise<void> {
  await (isTauri() ? invoke("show_board", { of }) : ask({ command: "show_board", of }));
}

/** Of a part's model, or of a works order. */
export async function showInBambuStudio(of: ModelOf | { order: string }): Promise<void> {
  await (isTauri() ? invoke("show_print", { of }) : ask({ command: "show_print", of }));
}

export async function pickFolder(title: string): Promise<string | null> {
  return isTauri() ? open({ title, directory: true }) : fromAddress("folder");
}

export async function pickModel(title: string): Promise<string | null> {
  return isTauri() ? open({ title, filters: [{ name: "Models", extensions: ["step", "stp", "stl", "3mf", "obj"] }] }) : fromAddress("model");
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

/** What the last link from another app asks for, once. A browser has it in its address: `?link=jobview://open…`. */
export async function asked(): Promise<Link | null> {
  if (isTauri()) return invoke("asked");
  const url = fromAddress("link");
  if (!url) return null;
  history.replaceState(null, "", "/");
  return JSON.parse(await ask({ command: "asked", url }));
}

/** Calls `run` when there is a link to ask for. */
export function onLink(run: () => void): void {
  if (isTauri()) void listen("link", run);
}

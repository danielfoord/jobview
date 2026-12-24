// The parts of the window that the pages are drawn in.

export const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
export const [nav, tools, list, main, detail, status, message] = [$("nav"), $("tools"), $("list"), $("main"), $("detail"), $("status"), $("message")];
export const searchBox = $<HTMLInputElement>("search");

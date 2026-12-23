// The theme setting, as in StepView. `data-theme` on the root element selects the colours in styles.css.
import { invoke, isTauri } from "@tauri-apps/api/core";

const THEMES = ["system", "light", "dark"] as const;
type Theme = (typeof THEMES)[number];
const KEY = "theme"; // also read by public/theme.js

const ICONS: Record<Theme, string> = {
  system: '<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor"/>',
  light: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1"/>',
  dark: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/>',
};

/** `onChange` is called when other colours are showing. Gives what the menu needs to set the theme. */
export function themeButton(button: HTMLButtonElement, onChange: () => void): (theme: string) => void {
  const system = matchMedia("(prefers-color-scheme: light)");
  const saved = localStorage.getItem(KEY) as Theme;
  let choice: Theme = THEMES.includes(saved) ? saved : "system";
  const after = () => THEMES[(THEMES.indexOf(choice) + 1) % THEMES.length]!;
  const apply = () => {
    document.documentElement.dataset.theme = choice === "system" ? (system.matches ? "light" : "dark") : choice;
    button.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[choice]}</svg>`;
    button.title = `Theme: ${choice}. Click for ${after()}.`;
    button.setAttribute("aria-label", `Theme: ${choice}`);
    // The title bar, the menu and the dialogs.
    if (isTauri()) void invoke("set_theme", { theme: choice });
    onChange();
  };
  system.addEventListener("change", apply);
  const set = (theme: string) => {
    choice = theme as Theme;
    localStorage.setItem(KEY, choice);
    apply();
  };
  button.addEventListener("click", () => set(after()));
  apply();
  return set;
}

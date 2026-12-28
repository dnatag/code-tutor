// Light or dark colours, or whatever the system uses.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { $, report } from "./dom";
import { choice } from "./learner";
import { t } from "./text";

type Theme = "system" | "light" | "dark";

/** What the learner chose. The system decides until then. */
export function savedTheme(): Theme {
  const saved = localStorage.getItem("theme");
  return saved === "light" || saved === "dark" ? saved : "system";
}

const themes = (): [Theme, string][] => [["system", t.themeSystem], ["light", t.themeLight], ["dark", t.themeDark]];

/** Shows the page and the frame of the window in these colours. */
export function showTheme(theme: Theme) {
  document.documentElement.dataset.theme = theme;
  $<HTMLSelectElement>("home-theme").value = theme;
  // On Linux, asking for the system's colours stops the app for up to 5 seconds when the desktop doesn't answer.
  // A window follows the system when it opens, and keeps its theme when the page is loaded again.
  if (theme === (sessionStorage.getItem("windowTheme") ?? "system")) return;
  sessionStorage.setItem("windowTheme", theme);
  getCurrentWindow().setTheme(theme === "system" ? null : theme).catch(report);
}

/** Shows each choice at once, while the dialog is open. Closing it brings back the saved one. */
export function offerThemes(dialog: HTMLDialogElement) {
  $("themes").replaceChildren(choice(t.theme, themes(), savedTheme(), showTheme));
  dialog.onclose = () => showTheme(savedTheme());
}

export const saveTheme = (theme = document.documentElement.dataset.theme ?? "system") => localStorage.setItem("theme", theme);

/** The menu on the page with the courses. What is chosen there counts at once. */
export function connectThemeMenu() {
  const menu = $<HTMLSelectElement>("home-theme");
  menu.replaceChildren(...themes().map(([theme, text]) => new Option(text, theme)));
  menu.value = savedTheme();
  menu.onchange = () => {
    showTheme(menu.value as Theme);
    saveTheme();
  };
}

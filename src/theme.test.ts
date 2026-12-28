// @vitest-environment jsdom
import { beforeEach, expect, test, vi } from "vitest";
import page from "../index.html?raw";

const setTheme = vi.hoisted(() => vi.fn(async (_theme: string | null) => {}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTheme }) }));

const { connectThemeMenu, offerThemes, savedTheme, saveTheme, showTheme } = await import("./theme");
const shown = () => document.documentElement.dataset.theme;
const choose = (theme: string) => document.querySelector<HTMLElement>(`#themes [value=${theme}]`)!.click();
const close = (dialog: HTMLElement) => dialog.dispatchEvent(new Event("close"));

function openDialog() {
  const dialog = document.querySelector<HTMLDialogElement>("#about")!;
  offerThemes(dialog);
  return dialog;
}

beforeEach(() => {
  document.body.innerHTML = page.slice(page.indexOf("<body>"), page.indexOf("</body>"));
  localStorage.clear();
  sessionStorage.clear();
  setTheme.mockClear();
  showTheme(savedTheme());
});

test("follows the system until the learner chooses", () => {
  expect(shown()).toBe("system");
  localStorage.setItem("theme", "purple");
  expect(savedTheme()).toBe("system");
});

test("tells the window only what changes", () => {
  expect(setTheme).not.toHaveBeenCalled();
  showTheme("dark");
  showTheme("dark");
  showTheme("system");
  expect(setTheme.mock.calls).toEqual([["dark"], [null]]);
});

test("tells a new window the saved theme", () => {
  localStorage.setItem("theme", "light");
  showTheme(savedTheme());
  expect(setTheme.mock.calls).toEqual([["light"]]);
});

test("takes back a theme that was only tried, when the page is loaded again", () => {
  openDialog();
  choose("dark");
  delete document.documentElement.dataset.theme;
  showTheme(savedTheme());
  expect(setTheme.mock.calls).toEqual([["dark"], [null]]);
});

test("shows a theme at once, and keeps it when it is saved", () => {
  const dialog = openDialog();
  choose("dark");
  expect(shown()).toBe("dark");
  expect(setTheme).toHaveBeenLastCalledWith("dark");
  saveTheme();
  close(dialog);
  expect([shown(), savedTheme()]).toEqual(["dark", "dark"]);
  openDialog();
  expect(document.querySelector<HTMLInputElement>("#themes [value=dark]")!.checked).toBe(true);
});

test("brings the saved theme back when the dialog is cancelled", () => {
  const dialog = openDialog();
  choose("light");
  close(dialog);
  expect([shown(), savedTheme()]).toEqual(["system", "system"]);
});

test("the menu on the page with the courses keeps its choice at once, and follows the dialog", () => {
  connectThemeMenu();
  const menu = document.querySelector<HTMLSelectElement>("#home-theme")!;
  expect(menu.value).toBe("system");
  menu.value = "dark";
  menu.dispatchEvent(new Event("change"));
  expect([shown(), savedTheme()]).toEqual(["dark", "dark"]);
  openDialog();
  choose("light");
  expect(menu.value).toBe("light");
});

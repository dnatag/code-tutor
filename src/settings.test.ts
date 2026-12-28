// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import page from "../index.html?raw";

vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setTheme: async () => {} }) }));
HTMLDialogElement.prototype.showModal ??= () => {};

test("the row under an answer names the agent that was just chosen", async () => {
  document.body.innerHTML = page.slice(page.indexOf("<body>"), page.indexOf("</body>"));
  const { api } = await import("./api");
  const { reloadSettings } = await import("./settings");
  const { WaitingRow } = await import("./waiting");
  const agents = [{ value: "claude", name: "Claude Code" }, { value: "codex", name: "Codex" }];
  vi.spyOn(api, "overview").mockResolvedValue({ agents, agent: "codex", model: null, thinking: null } as never);
  await reloadSettings();
  const row = new WaitingRow(0, () => {});
  row.show({ text: "", doing: "Starting", reading: null, seconds: 0 });
  expect(row.node.querySelector("span")!.textContent).toBe("Starting Codex");
  row.end();
});

test("a language that can't be saved leaves the saved theme as it was", async () => {
  document.body.innerHTML = page.slice(page.indexOf("<body>"), page.indexOf("</body>"));
  localStorage.setItem("theme", "light");
  const { api } = await import("./api");
  const { connectLearner } = await import("./settings");
  vi.spyOn(api, "useLanguage").mockRejectedValue(new Error("no room"));
  const save = vi.fn(async () => {});
  const profile = { skills: [], about: "" };
  connectLearner(document.querySelector<HTMLElement>("#background")!, async () => ({ profile, stack: [], ideas: [], project: null, aim: null }) as never, save);
  document.querySelector<HTMLElement>("#background")!.click();
  await vi.waitFor(() => expect(document.querySelector("#themes [value=dark]")).not.toBeNull());
  document.querySelector<HTMLElement>("#themes [value=dark]")!.click();
  document.querySelector<HTMLSelectElement>("#about-language select")!.value = "zh-Hans";
  document.querySelector("#change")!.dispatchEvent(new Event("submit", { cancelable: true }));
  await vi.waitFor(() => expect(document.querySelector("#about-problem")!.textContent).not.toBe(""));
  expect(save).toHaveBeenCalled();
  expect(localStorage.getItem("theme")).toBe("light");
});

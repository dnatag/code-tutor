// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import page from "../index.html?raw";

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

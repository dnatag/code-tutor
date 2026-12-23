import { expect, it } from "vitest";
import { matching, nameOf } from "./assistants";

const agents = [{ value: "opencode", name: "OpenCode" }];

it("names who answers", () => {
  const named = (model: string | null, thinking: string | null) => nameOf({ agents, agent: "opencode", model, thinking });
  expect(named("OpenCode Go / DeepSeek V4.1 Flash", "Thinking: high")).toBe("OpenCode · DeepSeek V4.1 Flash · High");
  expect(named("opencode-go/deepseek-v4.1-flash", "max")).toBe("OpenCode · deepseek-v4.1-flash · Max");
  expect(named(null, "Default")).toBe("OpenCode · Default model");
});

it("finds a model by any words of its name or agent", () => {
  const models = ["Go/DeepSeek Flash", "Zen/DeepSeek Pro"].map((name) => ({ agent: "opencode", value: name, name }));
  const found = (text: string) => matching(models, text, () => "OpenCode").map(({ name }) => name);
  expect(found("flash deep")).toEqual(["Go/DeepSeek Flash"]);
  expect(found("opencode pro")).toEqual(["Zen/DeepSeek Pro"]);
  expect(found("")).toHaveLength(2);
});

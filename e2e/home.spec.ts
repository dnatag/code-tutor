import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { reload } from "./page";

// Runs after course.spec.ts, without a project on the command line.
const agents = (text: string) => {
  const state = join(process.env.CODE_TUTOR_E2E!, "state");
  mkdirSync(state, { recursive: true });
  writeFileSync(join(state, "agents.toml"), text);
};

describe("the home page", () => {
  it("offers the projects that have lessons", async () => {
    await reload(); // Both apps start before the first test, when there were no lessons yet.
    await expect($("#open-folder")).toBeDisplayed();
    await expect($("#recent button")).toHaveText(expect.stringContaining("shop"));
    await expect($("#lesson")).not.toBeDisplayed();
  });

  it("says what is wrong in agents.toml", async () => {
    agents("hide = ['pie']");
    await $("#recent button").click();
    await expect($("#problem")).toHaveText(expect.stringContaining('there is no agent "pie"'));
    await expect($("#home")).toBeDisplayed();
  });

  it("continues a course where it stopped", async () => {
    agents("[[agent]]\nid = 'mine'\nname = 'My agent'\ncommand = ['my-agent']\n");
    await $("#recent button").click();
    await expect($("#talk h1")).toHaveText("Lesson 1: What does add do?");
    await expect($("#project")).toHaveText("shop");
    await expect($("#home")).not.toBeDisplayed();
  });

  it("offers the agent from agents.toml", async () => {
    await $("#assistant").click();
    await $("#agents").$("button=My agent").click();
    // It can't start, which must not get in the way of choosing another one.
    await expect($("#models .hint")).toHaveText(expect.stringContaining("My agent"));
    await browser.waitUntil(async () => !(await $("#models .hint").getText()).startsWith("Asking"));
    await $("#agents").$("button=scripted-agent").click();
    await expect($("#models .offer.at")).toBeDisplayed();
  });
});

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { lookAt, reload, windowTitle } from "./page";

// Runs after course.spec.ts, without a project on the command line.
const agents = (text: string) => {
  const state = join(process.env.KNOW_WHY_E2E!, "state");
  mkdirSync(state, { recursive: true });
  writeFileSync(join(state, "agents.toml"), text);
};

describe("the home page", () => {
  it("lists the courses", async () => {
    await reload(); // Both apps start before the first test, when there were no lessons yet.
    await expect($("#open-folder")).toBeDisplayed();
    await expect($("#course-list .open")).toHaveText(expect.stringContaining("shop"));
    await expect($("#lesson")).not.toBeDisplayed();
  });

  it("has the sidebar, with what needs no project", async () => {
    await expect($("#to-courses")).toHaveAttribute("aria-current", "page");
    await expect($("#to-lessons")).not.toBeDisplayed();
    await expect($("#changed")).not.toBeDisplayed();
    await $("#background").click();
    await expect($("#about[open]")).toExist();
    await $("#cancel").click();
    await expect($("#home-theme")).toHaveValue("system");
  });

  it("shows where to go on, and finds a course", async () => {
    await expect($("#latest-title")).toHaveText("What does add do?");
    await expect($("#course-list li")).toHaveText(expect.stringContaining("Lesson 1: What does add do?"));
    await lookAt("courses");
    await $("#find-course").setValue("who calls");
    await expect($$("#course-list li")).toBeElementsArrayOfSize(1);
    await $("#find-course").setValue("nothing like it");
    await expect($("#no-course")).toBeDisplayed();
    await $("#find-course").setValue("shop");
    await expect($("#latest")).not.toBeDisplayed();
    await $("#kinds").$("button*=Finished").click();
    await expect($("#no-course")).toBeDisplayed();
    await $("#kinds").$("button*=All").click();
  });

  it("removes a course and brings it back", async () => {
    await $("#course-list .icon").click();
    await browser.saveScreenshot("e2e/output/removing.png");
    await $("#keep-course").click();
    await expect($$("#course-list li")).toBeElementsArrayOfSize(1);
    await $("#course-list .icon").click();
    await $("#remove-course").click();
    await expect($("#first-time")).toBeDisplayed();
    await browser.saveScreenshot("e2e/output/first-time.png");
    await $("#undo button").click();
    await expect($$("#course-list li")).toBeElementsArrayOfSize(1);
    await expect($("#undo")).not.toBeDisplayed();
  });

  it("says what is wrong in agents.toml", async () => {
    agents("hide = ['pie']");
    await $("#course-list .open").click();
    await expect($("#problem")).toHaveText(expect.stringContaining('there is no agent "pie"'));
    await expect($("#home")).toBeDisplayed();
  });

  it("continues a course where it stopped", async () => {
    agents("[[agent]]\nid = 'mine'\nname = 'My agent'\ncommand = ['my-agent']\n");
    await $("#course-list .open").click();
    await expect($("#talk h1")).toHaveText("What does add do?");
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

  it("goes back to the courses", async () => {
    await $("#done-assistants").click();
    await $("#to-courses").click();
    await expect($("#course-list .open")).toHaveText("shop");
    await expect($("#to-lessons")).not.toBeDisplayed();
    await browser.waitUntil(async () => (await windowTitle()) === "Know-Why");
  });
});

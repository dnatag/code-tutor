import { $, browser, expect } from "@wdio/globals";

// Runs after course.spec.ts, without a project on the command line.
describe("the home page", () => {
  it("offers the projects that have lessons", async () => {
    await browser.refresh(); // Both apps start before the first test, when there were no lessons yet.
    await expect($("#open-folder")).toBeDisplayed();
    await expect($("#recent button")).toHaveText(expect.stringContaining("shop"));
    await expect($("#lesson")).not.toBeDisplayed();
  });

  it("continues a course where it stopped", async () => {
    await $("#recent button").click();
    await expect($("#talk h1")).toHaveText("Lesson 1: What does add do?");
    await expect($("#project")).toHaveText("shop");
    await expect($("#home")).not.toBeDisplayed();
  });
});

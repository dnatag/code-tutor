import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";
import { diagramFits } from "./page";

// Runs last, in a project where a coding agent has left a branch with a commit and an uncommitted file.
describe("a change", () => {
  it("offers unfinished work", async () => {
    await expect($("#welcome-title")).toHaveText("Learn till");
    await $("#changed").click();
    await expect($$("#found li")).toBeElementsArrayOfSize(1);
    await expect($("#found .change b")).toHaveText("large-sums");
    await expect($("#found .change small")).toHaveText(expect.stringContaining("1 commit and 1 uncommitted file"));
    await expect($("#found .quiet")).toHaveText("since main");
  });

  it("teaches the change with a diagram", async () => {
    await $("#found .change").click();
    // Starts at once, because the learner's background is known. Without protection, they must agree first.
    if (process.platform !== "darwin") {
      await expect($("#welcome-title")).toHaveText("Learn what changed");
      await expect($("#knows [aria-label=Python]")).toExist(); // The form is there, so the button stays where it is.
      await $("#start").click();
    }
    await expect($("#talk h1")).toHaveText("What happens to a large sum?");
    await expect($$(".diagram .part")).toBeElementsArrayOfSize(5);
    await expect($("#where")).toHaveText("large-sums since main · 1 of 2 files in the lesson");
    await expect($("#next")).not.toBeDisplayed();
    // Nothing overlaps, and everything is inside the lesson, also in a narrow one.
    for (const width of ["", "25vw"]) {
      await browser.execute((width) => document.documentElement.style.setProperty("--lesson", width), width);
      // The system draws a window later when nobody can see it.
      await browser.waitUntil(diagramFits, { timeoutMsg: `the diagram doesn't fit, with a lesson of ${width || "the usual width"}` });
    }
    await browser.execute(() => document.documentElement.style.removeProperty("--lesson"));
  });

  it("opens the changed code from a box", async () => {
    await $(".diagram .part.changed").click();
    await expect($("#path")).toHaveText("src/lib.rs");
    await expect($(".row.removed code")).toHaveText("a + b");
    await expect($(".row.added code")).toHaveText("a.saturating_add(b)");
    await $("#hop").click();
    await expect($$(".row.marked")).toBeElementsArrayOfSize(2);
  });

  it("explains changed lines", async () => {
    await expect($("#to-lab")).not.toBeDisplayed(); // A change has no notes to save to.
    await $(".row.removed b").click();
    await $("#explain").click();
    await expect($("#asking .bar")).toHaveText("Line 2 of the old version");
    await $("#asking").$("button=Line by line").click();
    await expect($(".thread .tutor")).toBeDisplayed();
    await expect($(".thread .changed")).not.toExist();
    await expect($(".thread .working")).not.toExist();
    await expect($(".thread").$("button=Another way")).not.toBeDisplayed(); // Nobody edits a frozen copy.
  });

  it("lists what the lesson leaves out", async () => {
    await $("#place").click();
    await expect($("#files")).toHaveText(expect.stringContaining("Not in the lesson (1)"));
    await $("#files a.added").click();
    await expect($("#path")).toHaveText("src/receipt.rs");
    await expect($("#hop")).toHaveText("New file");
  });

  it("says when the work has changed since", async () => {
    await expect($("#moved-on")).not.toBeDisplayed();
    writeFileSync(join(process.env.KNOW_WHY_E2E!, "till/src/receipt.rs"), "// Rewritten.\n");
    await browser.execute(() => dispatchEvent(new Event("focus")));
    await expect($("#moved-on")).toBeDisplayed();
  });

  it("goes back to the project and keeps the lesson", async () => {
    await $("#to-project").click();
    await expect($("#welcome-title")).toHaveText("Learn till");
    await $("#changed").click();
    await $("#taught .change").click();
    await expect($("#talk h1")).toHaveText("What happens to a large sum?");
    await expect($("#next")).not.toBeDisplayed();
  });
});

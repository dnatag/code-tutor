import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";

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
      await $("#start").click();
    }
    await expect($("#talk h1")).toHaveText("What happens to a large sum?");
    await expect($$(".diagram .part")).toBeElementsArrayOfSize(5);
    await expect($("#where")).toHaveText("large-sums since main · 1 of 2 files in the lesson");
    await expect($("#next")).not.toBeDisplayed();
    // Nothing overlaps, and everything is inside the lesson, also in a narrow one.
    for (const width of ["", "25vw"]) {
      await browser.execute((width) => document.documentElement.style.setProperty("--lesson", width), width);
      const fits = () =>
        browser.execute(() => {
          const boxes = [...document.querySelectorAll(".diagram .part, .diagram i")].map((box) => box.getBoundingClientRect());
          const room = document.querySelector(".diagram")!.getBoundingClientRect();
          const outside = boxes.some((box) => box.left < room.left - 1 || box.right > room.right + 1);
          const overlap = boxes.some((a, index) =>
            boxes
              .slice(index + 1)
              .some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom),
          );
          return !outside && !overlap;
        });
      // The system draws a window later when nobody can see it.
      await browser.waitUntil(fits, { timeoutMsg: `the diagram doesn't fit, with a lesson of ${width || "the usual width"}` });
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
    await $(".row.removed b").click();
    await $("#explain").click();
    await expect($("#asking .bar")).toHaveText("Line 2 of the old version");
    await $("#asking").$("button=Line by line").click();
    await expect($(".thread .tutor")).toBeDisplayed();
    await expect($(".thread .changed")).not.toExist();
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
    writeFileSync(join(process.env.CODE_TUTOR_E2E!, "till/src/receipt.rs"), "// Rewritten.\n");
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

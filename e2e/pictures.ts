import { join } from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";

const MINUTES = 60_000;

const take = async (name: string) => {
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.pause(500); // Scrolling and colours come to rest.
  await browser.saveScreenshot(join(import.meta.dirname, `output/pictures/${name}.png`));
};

const lessonIsThere = async () => {
  await $("#talk h1").waitForExist({ timeout: 5 * MINUTES });
  await $("#talk .working").waitForExist({ timeout: 5 * MINUTES, reverse: true });
  await expect($("#talk .check")).toHaveText(expect.stringMatching(/checked against|corrected/i), { wait: 5 * MINUTES });
};

const scrollTo = (selector: string) =>
  browser.execute((selector) => document.querySelector(selector)!.scrollIntoView({ block: "start" }), selector);

describe("the pictures for the README", () => {
  it("writes the first lesson and the course", async () => {
    await browser.setWindowSize(1360, 960);
    await $("#start").click();
    await lessonIsThere();
    await $("#look-over").waitForDisplayed({ timeout: 5 * MINUTES });
  });

  it("shows the course", async () => {
    await $("#look-over button").click();
    await expect($("#lessons li:first-child")).toBeDisplayed();
    await take("course");
    await $("#done-choosing").click();
  });

  it("follows the steps through the code", async () => {
    await $("#talk .journey > li:first-child .waypoint").click();
    await scrollTo("#talk .lead");
    await take("whole-picture");
    await $("#talk .journey > li:nth-child(2) .waypoint").click();
    await scrollTo("#talk .journey");
    await take("steps");
  });

  it("explains some lines with a diagram", async () => {
    await $("#open").click();
    await $("#search").setValue("tutor/check.rs");
    await $("#choices .choice:first-child").click();
    await expect($("#path")).toHaveText(expect.stringContaining("check.rs"));
    // How one session looks for mistakes, and another judges what it found.
    await browser.execute(() => {
      const rows = [...document.querySelectorAll<HTMLElement>("#code [data-line]")];
      const text = (row: HTMLElement) => row.querySelector("code")!.textContent!.trimEnd();
      const first = rows.findIndex((row) => text(row).includes("async fn check("));
      const last = rows.findIndex((row, index) => index > first && text(row) === "    }");
      const press = (row: HTMLElement, shiftKey: boolean) => {
        for (const type of ["mousedown", "mouseup", "click"]) {
          row.querySelector("b")!.dispatchEvent(new MouseEvent(type, { bubbles: true, shiftKey }));
        }
      };
      press(rows[first]!, false);
      press(rows[last]!, true);
    });
    await $("#explain").click();
    await $("#asking").$("button=Diagram").click();
    await browser.waitUntil(async () => (await $$(".thread .step").length) > 0, { timeout: 5 * MINUTES });
    await $(".thread .working").waitForExist({ timeout: 5 * MINUTES, reverse: true });
    await scrollTo(".thread");
    await browser.execute(() => document.querySelector("#code")!.scrollBy(-1000, -250));
    await take("ask");
  });

  it("does an experiment in the lab", async () => {
    await $("#to-lab").click();
    await $("#talk [data-topic]:first-child").waitForExist({ timeout: 5 * MINUTES });
    await $("#talk .working").waitForExist({ timeout: 5 * MINUTES, reverse: true });
    await $("#talk [data-topic]:first-child").click();
    await $("#lab-guess").setValue("Only this one place changes. Nothing else notices.");
    await $("#experiment button[type=submit]").click();
    await $("#talk .language-diff").waitForExist({ timeout: 5 * MINUTES });
    await $("#talk .working").waitForExist({ timeout: 5 * MINUTES, reverse: true });
    await browser.execute(() => {
      const links = document.querySelectorAll<HTMLElement>("#talk > :last-child a.file");
      links[0]?.click(); // So that the code beside it is what the answer is about.
      document.querySelector("#talk .language-diff")!.scrollIntoView({ block: "center" });
    });
    await take("lab");
  });

  it("teaches a change", async () => {
    await $("#changed").click();
    await expect($("#found .change b")).toHaveText("whole-picture");
    await $("#found .change").click();
    await expect($("#where")).toHaveText(expect.stringContaining("since main"), { wait: 5 * MINUTES });
    await lessonIsThere();
    await scrollTo("#talk h1");
    await $$("#talk .diagram a.part")[0]!.click();
    await take("change");
  });
});

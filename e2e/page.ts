import { $, browser, expect } from "@wdio/globals";

/**
 * Loads the page again. The driver returns before the old page is gone, so without waiting, a click can begin on the
 * old page and end on the new one.
 */
export async function reload() {
  await browser.execute(() => document.documentElement.setAttribute("data-old", ""));
  await browser.refresh();
  await expect($("html[data-old]")).not.toExist();
}

/** What the system shows as the name of the window, which no screenshot of the page has. */
export const windowTitle = () =>
  browser.execute(() => (window as any).__TAURI_INTERNALS__.invoke("plugin:window|title", { label: "main" }) as Promise<string>);

/** Saves the page in light colours and in the smallest window. A person looks at these; no test compares them. */
export async function lookAt(name: string) {
  // The build turns light-dark() into these two variables, and only the system's own setting changes them.
  await browser.execute(() => {
    document.documentElement.style.setProperty("--lightningcss-light", "initial");
    document.documentElement.style.setProperty("--lightningcss-dark", " ");
  });
  await browser.saveScreenshot(`e2e/output/${name}-light.png`);
  await browser.execute(() => {
    document.documentElement.style.removeProperty("--lightningcss-light");
    document.documentElement.style.removeProperty("--lightningcss-dark");
  });
  await browser.setWindowSize(760, 600);
  await browser.pause(300); // The window is drawn again a little later.
  await browser.saveScreenshot(`e2e/output/${name}-small.png`);
  await browser.setWindowSize(1360, 860);
}

/** Whether nothing in the first diagram overlaps, and everything is inside the lesson. */
export const diagramFits = () =>
  browser.execute(() => {
    const diagram = document.querySelector(".diagram")!;
    const boxes = [...diagram.querySelectorAll(".part, i")].map((box) => box.getBoundingClientRect());
    const room = diagram.getBoundingClientRect();
    const outside = boxes.some((box) => box.left < room.left - 1 || box.right > room.right + 1);
    const overlap = boxes.some((a, index) =>
      boxes.slice(index + 1).some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom),
    );
    return !outside && !overlap;
  });

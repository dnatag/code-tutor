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

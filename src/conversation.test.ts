// @vitest-environment jsdom
import { expect, test } from "vitest";
import { tutorSaid } from "./conversation";
import { placeOf } from "./links";

test("links to code survive the sanitizer, also on Windows", () => {
  for (const path of ["/x/a.rs", "C:/x/a.rs"]) {
    const link = tutorSaid(`See [a.rs:12](${path}:12).`).querySelector("a")!;
    expect(link.classList.contains("file")).toBe(true);
    expect(placeOf(link.getAttribute("href")!)).toEqual({ path, line: 12, end: 12 });
  }
});

test("a link can't run code", () => {
  expect(tutorSaid("[x](javascript:alert(1))").querySelector("a")?.hasAttribute("href")).toBeFalsy();
});

test("only a diagram from the app is drawn", () => {
  for (const text of ["not json", "{}", '"boxes"']) {
    expect(tutorSaid(`\`\`\`diagram\n${text}\n\`\`\``).querySelector("pre")?.textContent.trim()).toBe(text);
  }
  expect(tutorSaid("```diagram\n```").querySelector(".drawing")).not.toBeNull();
});

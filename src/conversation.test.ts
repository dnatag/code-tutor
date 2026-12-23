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
  const lost = '{"parts":[],"steps":[{"from":"A","to":"A","label":"Wait","reply":false,"link":null}]}';
  const script = '{"parts":[{"id":"A","label":"A"}],"steps":[{"from":"A","to":"A","label":"Wait","reply":false,"link":"javascript:alert(1)"}]}';
  for (const text of ["not json", "null", "{}", '"boxes"', lost, script]) {
    expect(tutorSaid(`\`\`\`diagram\n${text}\n\`\`\``).querySelector("pre")?.textContent.trim()).toBe(text);
  }
  const sequence = { parts: [{ id: "A", label: "App" }], steps: [{ from: "A", to: "A", label: "Wait", reply: false, link: "a.rs:1" }] };
  const drawn = tutorSaid(`\`\`\`diagram\n${JSON.stringify(sequence)}\n\`\`\``);
  expect(drawn.querySelector("a.step")?.getAttribute("href")).toBe("a.rs:1");
  expect(tutorSaid("```diagram\n```").querySelector(".drawing")).not.toBeNull();
});

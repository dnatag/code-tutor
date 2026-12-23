// @vitest-environment jsdom
import { expect, test } from "vitest";
import { factCheckOf } from "./check";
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
  const linking = (link: string) =>
    JSON.stringify({ parts: [{ id: "A", label: "A" }], steps: [{ from: "A", to: "A", label: "Wait", reply: false, link }] });
  const unsafe = ["javascript:alert(1)", " javascript:alert(1)", "javascript:0;alert(1)", "java\tscript:alert(1)", "data:0,abc", "https://x.org"];
  const nameless = '{"boxes":[{"id":"","label":"A","decision":false,"state":"same","link":null}],"arrows":[]}';
  for (const text of ["not json", "null", "{}", '"boxes"', lost, nameless, ...unsafe.map(linking)]) {
    expect(tutorSaid(`\`\`\`diagram\n${text}\n\`\`\``).querySelector("pre")?.textContent.trim()).toBe(text);
  }
  for (const link of ["/x/a.rs:1", "C:/x/a.rs:1", "a.rs:1"]) {
    expect(tutorSaid(`\`\`\`diagram\n${linking(link)}\n\`\`\``).querySelector("a.step")).not.toBeNull();
  }
  const sequence = { parts: [{ id: "A", label: "App" }], steps: [{ from: "A", to: "A", label: "Wait", reply: false, link: "a.rs:1" }] };
  const drawn = tutorSaid(`\`\`\`diagram\n${JSON.stringify(sequence)}\n\`\`\``);
  expect(drawn.querySelector("a.step")?.getAttribute("href")).toBe("a.rs:1");
  expect(tutorSaid("```diagram\n```").querySelector(".drawing")).not.toBeNull();
});

test("a correction that isn't in the lesson is shown at once", () => {
  const found = { says: "Click Go", because: "It says Start.", instead: "Click Start", applied: true };
  const drawn = (applied: boolean) =>
    factCheckOf("lesson", { type: "done", corrections: [{ ...found, applied }] }) as HTMLDetailsElement;
  expect(drawn(true).open).toBe(false);
  expect(drawn(false).open).toBe(true);
  expect(drawn(true).textContent).toContain("1 correction");
});

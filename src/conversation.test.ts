// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import { api, type Conversation, type FactCheck } from "./api";
import { factCheckOf, markOutdated } from "./check";
import { ConversationView, tutorSaid } from "./conversation";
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

const same = { changed: [], gone: [], elsewhere: [] };

test("a correction that isn't in the lesson is shown at once", () => {
  const found = { says: "Click Go", because: "It says Start.", instead: "Click Start", applied: true };
  const drawn = (applied: boolean) =>
    factCheckOf("lesson", { type: "done", problem: null, corrections: [{ ...found, applied }] }, same) as HTMLDetailsElement;
  expect(drawn(true).open).toBe(false);
  expect(drawn(false).open).toBe(true);
  expect(drawn(true).textContent).toContain("1 correction");
});

test("a lesson says when its code has changed", () => {
  const right: FactCheck = { type: "done", corrections: [], problem: null };
  expect(factCheckOf("lesson", right, same).querySelector("button")).toBeNull();
  const outdated = factCheckOf("lesson", right, { ...same, changed: ["/x/src/a.rs:3", "/x/src/a.rs:9"], gone: ["/x/b.rs:1"] });
  expect(outdated.textContent).toContain("in a.rs has changed since. b.rs is gone.");
  expect(outdated.querySelector("button")?.textContent).toBe("Check again");
  expect(outdated.querySelector(".right")).toBeNull();
  const elsewhere = factCheckOf("lesson", right, { ...same, elsewhere: ["src/a.rs"] });
  expect(elsewhere.querySelector(".right")).not.toBeNull();
  expect(elsewhere.textContent).toContain("a.rs changed, but it seems that no code");
  const failed = factCheckOf("lesson", { type: "done", corrections: [], problem: { type: "agentStopped", about: "Pi" } }, same);
  expect(failed.textContent).toContain("Pi stopped at once.");
  expect(failed.querySelector(".right")).not.toBeNull();
  expect(failed.querySelectorAll("button").length).toBe(1);
  const noQuota = factCheckOf("lesson", { type: "missing", problem: { type: "agentStopped", about: "Pi" } }, same);
  expect(noQuota.querySelector("button")!.matches(":not(.quiet)")).toBe(true);
  const unchecked = factCheckOf("lesson", { type: "missing", problem: null }, { ...same, changed: ["a.rs:1"] });
  expect(unchecked.querySelectorAll("button").length).toBe(1);
});

test("links to changed code are marked", () => {
  const lesson = tutorSaid("[a](/x/a.rs:3) [b](/x/a.rs:30) [c](/x/c.rs#L1-L2)");
  markOutdated(lesson, { ...same, changed: ["/x/a.rs:3"], gone: ["/x/c.rs#L1-L2"] });
  expect([...lesson.querySelectorAll("a.outdated")].map((link) => link.textContent)).toEqual(["a", "c"]);
});

test("news that comes while the page asks for the conversation isn't lost", async () => {
  const live = { text: "", doing: "Thinking" as const, reading: null, seconds: 0 };
  let answer = (_: Conversation) => {};
  vi.spyOn(api, "conversation").mockReturnValue(new Promise((resolve) => (answer = resolve)));
  const page = document.createElement("div");
  const view = new ConversationView("a", page);
  const refreshed = view.refresh();
  view.grow({ ...live, doing: "Reading the code", reading: { path: "src/lib.rs", line: 2 } });
  answer({ messages: [], live, check: null, since: null });
  await refreshed;
  expect(page.querySelector(".working a")?.textContent).toBe("lib.rs");
  view.close();
});

test("a diff shows what was removed and added", () => {
  const node = tutorSaid("```diff\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n same\n--- SQL\n+<b>\n\n```");
  expect([...node.querySelectorAll("span")].map((line) => [line.className, line.textContent])).toEqual([
    ["", "--- a/x\n"], ["", "+++ b/x\n"], ["", "@@ -1 +1 @@\n"], ["", " same\n"], ["removed", "--- SQL\n"], ["added", "+<b>\n"], ["", "\n"],
  ]);
});

test("suggested experiments are buttons, beside one for the learner's own", () => {
  const topics = (text: string) => [...tutorSaid(text).querySelectorAll<HTMLElement>(".topics [data-topic]")];
  const all = topics("```lab\n1. What if `add` <img src=x> [stopped](a.rs:1)?\n\n- And this?\n```");
  expect(all.map(({ dataset }) => dataset.topic)).toEqual(["What if `add` <img src=x> [stopped](a.rs:1)?", "And this?", ""]);
  expect(all[0]!.innerHTML).toBe("What if <code>add</code>  stopped?");
  expect(topics("```lab\nWhat if")).toHaveLength(2); // While the agent is still writing.
});

test("an experiment that was done is marked", async () => {
  const you = { from: "you" as const, text: "What if?", note: { type: "lab" as const, about: null } };
  const tutor = { from: "tutor" as const, text: "```lab\nWhat if?\nWhat else?\n```" };
  vi.spyOn(api, "conversation").mockResolvedValue({ messages: [tutor, you], live: null, check: null, since: null });
  const talk = document.createElement("div");
  await new ConversationView("lab", talk).refresh();
  expect([...talk.querySelectorAll(".topics .done")].map(({ textContent }) => textContent)).toEqual(["What if?"]);
});

// @vitest-environment jsdom
import { expect, test } from "vitest";
import { tutorSaid } from "./conversation";
import { firstWaypoint, followJourney, waypointsIn } from "./journey";
import { layOut } from "./lesson";

const LESSON = `# Lesson 2: What stops \`rm\`?

**In one sentence:** a fence does.

**The journey:** you delete a file.

1. **Ask.** The app asks. [a.rs:3](/x/shop/src/a.rs:3)
2. **Wait.** Nothing happens.

**The part to remember:** the last rule wins.

\`\`\`rust
rules
\`\`\`

Like a list.

*Left for later: the rest.*

**Your turn:** why?`;

const laidOut = (text: string, why = "", check: HTMLElement | null = null) => {
  const lesson = tutorSaid(text);
  layOut(lesson, why, check);
  return lesson;
};

test("lays out the parts of a lesson", () => {
  const check = document.createElement("div");
  const lesson = laidOut(LESSON, "A mistake deletes files.", check);
  expect(lesson.querySelector("h1")!.textContent).toBe("What stops rm?");
  expect(check.previousElementSibling!.textContent).toBe("Why this lesson: A mistake deletes files.");
  expect(lesson.querySelector(".lead")!.textContent).toContain("a fence does");
  expect([...lesson.querySelector(".remember")!.children].map(({ localName }) => localName)).toEqual(["p", "pre", "p"]);
  expect(lesson.querySelector(".journey .title")!.textContent).toBe("Ask.");
});

test("finds the steps that have code, by the path in the project", () => {
  followJourney("/x/shop", () => {});
  const lesson = laidOut(LESSON);
  expect(waypointsIn("src/a.rs")).toEqual([{ number: 1, place: { path: "/x/shop/src/a.rs", line: 3, end: 3 } }]);
  expect(waypointsIn("a.rs")).toEqual([]);
  expect([...lesson.querySelectorAll(".waypoint")].map(({ localName }) => localName)).toEqual(["button", "span"]);
});

test("leaves a lesson that is written in another way as it is", () => {
  const check = document.createElement("div");
  const lesson = laidOut("Some words.\n\n1. One\n2. Two", "Because.", check);
  expect(lesson.querySelector(".journey, .remember, .lead, .why")).toBeNull();
  expect(lesson.lastElementChild).toBe(check);
  expect(firstWaypoint()).toBeUndefined();
});

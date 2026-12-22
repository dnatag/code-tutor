// @vitest-environment jsdom
import { expect, test } from "vitest";
import type { Lesson } from "./api";

document.body.innerHTML = '<div id="contents"></div><button id="next"></button>';
const { nextStep, whereToContinue } = await import("./course");

const lesson = (id: string, state: "new" | "started" | "done"): Lesson => ({
  id,
  title: `About ${id}`,
  started: state !== "new",
  done: state === "done",
});

test("continues with the lesson that isn't finished", () => {
  expect(whereToContinue([])).toBeUndefined();
  expect(whereToContinue([lesson("a", "done"), lesson("b", "started"), lesson("c", "new")])?.id).toBe("b");
  expect(whereToContinue([lesson("a", "done"), lesson("b", "done"), lesson("c", "new")])?.id).toBe("b");
});

test("offers the next lesson until the course is finished", () => {
  const course = [lesson("a", "started"), lesson("b", "started")];
  expect(nextStep(course, "a")).toBe("Next lesson: About b");
  expect(nextStep(course, "b")).toBe("Finish this lesson");
  expect(nextStep([lesson("a", "done")], "a")).toBeNull();
  expect(nextStep([{ ...lesson("a", "started"), title: "" }], "a")).toBeNull();
});

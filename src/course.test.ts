// @vitest-environment jsdom
import { expect, test } from "vitest";
import type { Lesson, Progress } from "./api";

document.body.innerHTML = '<div id="contents"></div><button id="next"></button>';
const { aheadOf, nextStep, whereToContinue } = await import("./course");

const lesson = (id: string, progress: Progress): Lesson => ({ id, title: `About ${id}`, progress });
const course = (planning: boolean, ...lessons: Lesson[]) => ({ lessons, planning });

test("continues with the lesson that isn't finished", () => {
  expect(whereToContinue([])).toBeUndefined();
  expect(whereToContinue([lesson("a", "done"), lesson("b", "started"), lesson("c", "ready")])?.id).toBe("b");
  expect(whereToContinue([lesson("a", "done"), lesson("b", "done"), lesson("c", "ready")])?.id).toBe("b");
});

test("offers the next lesson until the course is finished", () => {
  const two = course(false, lesson("a", "started"), lesson("b", "started"));
  expect(nextStep(two, "a")).toEqual({ text: "Next lesson: About b", does: "finish" });
  expect(nextStep(two, "b")).toEqual({ text: "Finish this lesson", does: "finish" });
  expect(nextStep(course(false, lesson("a", "done"), lesson("b", "done")), "b")).toBeNull();
});

test("waits for the plan, and offers to make one when it is missing", () => {
  const first = lesson("a", "started");
  expect(nextStep(course(true, first), "a")?.does).toBeNull();
  expect(nextStep(course(false, first), "a")?.does).toBe("plan");
});

test("says what the agent does ahead", () => {
  const first = lesson("a", "started");
  expect(aheadOf(course(true, first), "a")).toBe("Planning the rest");
  expect(aheadOf(course(false, first, lesson("b", "writing")), "a")).toBe("Writing lesson 2");
  expect(aheadOf(course(false, first, lesson("b", "ready")), "a")).toBe("Lesson 2 is ready");
  expect(aheadOf(course(false, first, lesson("b", "new")), "a")).toBe("");
});

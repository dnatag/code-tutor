import { expect, test } from "vitest";
import type { Angle, Lesson, Offer, Progress, Refusal } from "./api";
import { basisOf, filtersOf, movesOf } from "./choices";

const lesson = (progress: Progress): Lesson => ({ id: progress, title: progress, why: "", angle: null, builds_on: [], progress });
const offer = (angle: Angle | null, refused: Refusal | null = null): Offer => ({ id: "", title: "", why: "", angle, builds_on: [], refused });

test("a lesson never goes before one that was opened", () => {
  const course = [lesson("done"), lesson("started"), lesson("ready"), lesson("new")];
  expect(course.map((_, at) => movesOf(course, at))).toEqual([
    { up: false, down: false },
    { up: false, down: false },
    { up: false, down: true },
    { up: true, down: false },
  ]);
});

test("offers only filters that have something, and keeps apart what was taken off", () => {
  expect(filtersOf([offer("risk"), offer("risk", "skipped"), offer(null, "known"), offer(null)])).toEqual([
    [null, 2], ["risk", 1], ["skipped", 1], ["known", 1],
  ]);
  expect(filtersOf([])).toEqual([[null, 0]]);
});

test("says what comes before a lesson, also when the learner has changed the order", () => {
  const course = [lesson("done"), lesson("ready"), lesson("new")];
  const offers = [{ ...offer(null, "skipped"), title: "x" }, { ...offer(null, "known"), title: "y" }];
  expect(basisOf({ builds_on: ["done", "new", "x", "y"] }, 1, { course, offers })).toBe(
    "Builds on lesson 1. Easier after lesson 3. Builds on “x”, which you skipped.",
  );
  expect(basisOf({ builds_on: ["y"] }, 1, { course, offers })).toBe("");
});

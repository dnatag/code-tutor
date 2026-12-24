import { expect, test } from "vitest";
import type { Angle, Lesson, Offer, Progress } from "./api";
import { filtersOf, movesOf } from "./choices";

const lesson = (progress: Progress): Lesson => ({ id: progress, title: progress, why: "", angle: null, progress });
const offer = (angle: Angle | null, skipped = false): Offer => ({ id: "", title: "", why: "", angle, skipped });

test("a lesson never goes before one that was opened", () => {
  const course = [lesson("done"), lesson("started"), lesson("ready"), lesson("new")];
  expect(course.map((_, at) => movesOf(course, at))).toEqual([
    { up: false, down: false },
    { up: false, down: false },
    { up: false, down: true },
    { up: true, down: false },
  ]);
});

test("offers only filters that have something, and keeps skipped lessons apart", () => {
  expect(filtersOf([offer("risk"), offer("risk", true), offer(null)])).toEqual([[null, 2], ["risk", 1], ["skipped", 1]]);
  expect(filtersOf([])).toEqual([[null, 0]]);
});

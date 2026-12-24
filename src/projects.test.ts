// @vitest-environment jsdom
import { expect, test } from "vitest";
import type { Course } from "./api";

document.body.innerHTML = (await import("../index.html?raw")).default;
const { isFinished, matching, placeIn, stateOf } = await import("./projects");

const course = (done: boolean[], reading: number | null = null, more: Partial<Course> = {}): Course => ({
  name: "shop",
  root: "/git/shop",
  missing: false,
  lessons: done.map((done, index) => ({ title: `About ${index + 1}`, why: "", done })),
  reading,
  used_at: 0,
  ...more,
});

test("goes on with the lesson that was open, which is the one that the project shows", () => {
  expect(placeIn(course([true, false, false], 2))).toBe(2);
  expect(placeIn(course([true, false, false], 0))).toBe(0);
  expect(placeIn(course([true, false], null))).toBe(1);
  expect(placeIn(course([false], null))).toBe(0);
});

test("says where the learner is", () => {
  expect(stateOf(course([true, false], 1))).toBe("Lesson 2: About 2");
  expect(stateOf(course([true, true], 1))).toBe("Finished, 2 lessons");
  expect(stateOf(course([]))).toBe("Not started");
  expect(stateOf(course([true], 0, { missing: true }))).toContain("not found");
  expect(isFinished(course([]))).toBe(false);
});

test("finds a course by its folder and lessons", () => {
  const all = [course([false, false]), course([], null, { root: "/work/api" })];
  expect(matching(all, "ABOUT shop")).toEqual([all[0]]);
  expect(matching(all, "work")).toEqual([all[1]]);
  expect(matching(all, " ")).toHaveLength(2);
});

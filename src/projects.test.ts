// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import { api, type Course } from "./api";

document.body.innerHTML = (await import("../index.html?raw")).default;
const { isFinished, matching, placeIn, showHome, stateOf } = await import("./projects");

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

test("offers no way to replace what the learner knows when it can't be read", async () => {
  vi.spyOn(api, "courses").mockResolvedValue([]);
  vi.spyOn(api, "leftovers").mockResolvedValue([
    { type: "unused", about: "/home/me/.know-why/shop-1.v2.json.older-2" },
    { type: "link", about: "/home/me/.know-why/notes/shop.md" },
    { type: "notMoved", about: { path: "/home/me/.code-tutor", reason: "Permission denied" } },
  ]);
  vi.spyOn(api, "profile").mockRejectedValue(new Error("not readable"));
  await expect(showHome()).rejects.toThrow("not readable");
  for (const id of ["home-background", "background"]) expect(document.querySelector<HTMLButtonElement>(`#${id}`)!.disabled).toBe(true);
});

test("says what an older version left behind", () => {
  const lines = [...document.querySelectorAll("#leftovers p")].map((line) => line.textContent);
  expect(lines[0]).toContain("shop-1.v2.json.older-2");
  expect(lines[1]).toContain("link");
  expect(lines[2]).toContain("Permission denied");
});

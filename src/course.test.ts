// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import type { Lesson, Progress } from "./api";

document.body.innerHTML = (await import("../index.html?raw")).default;
const { api } = await import("./api");
const { aheadOf, continueCourse, nextStep, openLesson, reloadCourse } = await import("./course");

const lesson = (id: string, progress: Progress): Lesson => ({ id, title: `About ${id}`, why: "", angle: null, builds_on: [], progress });
const course = (planning: boolean, ...lessons: Lesson[]) => ({ lessons, planning, planned: lessons.length > 1 });

test("offers the next lesson until the course is finished", () => {
  const two = course(false, lesson("a", "started"), lesson("b", "started"));
  expect(nextStep(two, "a")).toEqual({ text: "Next lesson: About b", does: "finish" });
  expect(nextStep(two, "b")).toEqual({ text: "Finish this lesson", does: "finish" });
  expect(nextStep(course(false, lesson("a", "done"), lesson("b", "done")), "b")).toBeNull();
  const offered = { ...course(false, lesson("a", "done"), lesson("b", "done")), offers: 2 };
  expect(nextStep(offered, "b")?.does).toBe("choose");
});

test("waits for the plan, and offers to make one when it is missing", () => {
  const first = lesson("a", "started");
  expect(nextStep(course(true, first), "a")?.does).toBeNull();
  expect(nextStep(course(false, first), "a")?.does).toBe("plan");
  expect(nextStep({ ...course(false, first, lesson("b", "started")), planned: false }, "b")?.does).toBe("plan");
  expect(nextStep({ ...course(false, first), planned: true }, "a")?.does).toBe("finish");
});

test("says what the agent does ahead", () => {
  const first = lesson("a", "started");
  expect(aheadOf(course(true, first), "a")).toEqual({ text: "Planning the rest", look: "planning" });
  expect(aheadOf(course(false, first, lesson("b", "writing")), "a")).toEqual({ text: "Writing lesson 2", look: "planning" });
  expect(aheadOf(course(false, first, lesson("b", "ready")), "a")).toEqual({ text: "Lesson 2 is ready", look: "ready" });
  expect(aheadOf(course(false, first, lesson("b", "new")), "a").text).toBe("");
});

test("opens the first lesson although news about the course arrives meanwhile", async () => {
  const course = [lesson("a", "started")];
  const overview = { agents: [], agent: "a", course, offers: [], ideas: [], profile: { skills: [], about: "" }, search: { state: "idle" }, planning: false, planned: true, reading: "a", change: null };
  vi.spyOn(api, "overview").mockImplementation(async () => overview as never);
  vi.spyOn(api, "openLesson").mockResolvedValue(undefined as never);
  vi.spyOn(api, "conversation").mockResolvedValue({ messages: [], live: null } as never);
  const starting = continueCourse();
  const news = reloadCourse();
  expect(await starting).toBe(true);
  await news;
  expect(openLesson()).toBe("a");
});

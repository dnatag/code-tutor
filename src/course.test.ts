// @vitest-environment jsdom
import { expect, test, vi } from "vitest";
import type { Lesson, Progress } from "./api";

document.body.innerHTML = (await import("../index.html?raw")).default;
const { api } = await import("./api");
const { aheadOf, connectCourse, continueCourse, nextStep, openLesson, reloadCourse } = await import("./course");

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

test("says why the lesson is in the course", async () => {
  const course = [{ ...lesson("why", "started"), why: "Everything depends on it" }];
  const overview = { agents: [], agent: "a", course, offers: [], ideas: [], profile: { skills: [], about: "" }, search: { state: "idle" }, planning: false, planned: true, reading: "why", change: null };
  vi.spyOn(api, "overview").mockImplementation(async () => overview as never);
  vi.spyOn(api, "openLesson").mockResolvedValue(undefined as never);
  const messages = [{ from: "you", text: "Teach me", note: null }, { from: "tutor", text: "# Lesson 1: Why\n\nIt adds.", note: null }];
  vi.spyOn(api, "conversation").mockResolvedValue({ messages, live: null, check: null, since: null } as never);
  await continueCourse();
  expect(document.getElementById("talk")!.textContent).toContain("Everything depends on it");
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

test("says why the open file can't be read again, but not that it is gone", async () => {
  const { openFile } = await import("./code");
  Element.prototype.scrollIntoView = () => {}; // jsdom has no layout.
  const read = vi.spyOn(api, "readFile").mockResolvedValueOnce({ path: "a.rs", lines: ["a"], numbers: null } as never);
  vi.spyOn(api, "outdatedLessons").mockResolvedValue([] as never);
  await openFile({ path: "a.rs", line: 1, end: 1 });
  connectCourse();
  const problem = document.getElementById("problem")!;
  const comeBack = async (error: unknown) => {
    read.mockClear();
    read.mockRejectedValueOnce(error);
    dispatchEvent(new Event("focus"));
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve));
  };
  await comeBack({ type: "noFile", about: "a.rs" });
  expect(problem.hidden).toBe(true);
  await comeBack({ type: "tooLarge", about: "a.rs" });
  expect(problem.hidden).toBe(false);
});

test("opens the list of lessons without the notes about changed code from last time", async () => {
  vi.spyOn(api, "chooseLessons").mockResolvedValue(undefined as never);
  vi.spyOn(api, "readFile").mockResolvedValue({ path: "a.rs", lines: ["a"], numbers: null } as never);
  const look = vi.spyOn(api, "outdatedLessons").mockResolvedValue(["a"]);
  const list = document.getElementById("place")!;
  const notes = () => document.querySelectorAll("#lessons .outdated").length;
  list.click();
  await vi.waitFor(() => expect(notes()).toBe(1));
  list.click();
  look.mockReturnValue(new Promise(() => {}));
  list.click();
  expect(document.getElementById("contents")!.hidden).toBe(false);
  expect(notes()).toBe(0);
});

// The list of lessons, the lesson that is open, and the way to the next one.
import { api, type Lesson } from "./api";
import { ConversationView } from "./conversation";
import { $, make, report } from "./dom";

const contents = $("contents");
const next = $<HTMLButtonElement>("next");
let course: Lesson[] = [];
let open: string | null = null;
let view: ConversationView | null = null;

/** The id of the lesson on the page, or null before the course starts. */
export const openLesson = () => open;

/** Where to continue: the first lesson that was started but not finished, or else the last one that was started. */
export function whereToContinue(lessons: Lesson[]): Lesson | undefined {
  const started = lessons.filter((lesson) => lesson.started);
  return started.find((lesson) => !lesson.done) ?? started.at(-1);
}

/** What the button under a lesson offers, or null when there is nothing left to do. */
export function nextStep(lessons: Lesson[], id: string): string | null {
  const at = lessons.findIndex((lesson) => lesson.id === id);
  const following = lessons[at + 1];
  if (following) return `Next lesson: ${following.title}`;
  return lessons[at]?.done || !lessons[at]?.title ? null : "Finish this lesson";
}

function showContents(shown: boolean) {
  contents.hidden = !shown;
  $("place").setAttribute("aria-expanded", String(shown));
  for (const id of ["talk", "say"]) $(id).hidden = shown;
  drawNext();
}

function drawNext() {
  const step = open && nextStep(course, open);
  next.hidden = !step || !contents.hidden;
  next.textContent = step;
  next.disabled = view?.answering ?? true;
}

function draw() {
  const at = course.findIndex((lesson) => lesson.id === open);
  const done = course.filter((lesson) => lesson.done).length;
  // There is no list to open until the agent has given the course.
  $("place").hidden = !course[at]?.title;
  $("where").textContent = `Lesson ${at + 1} of ${course.length}`;
  $("steps").replaceChildren(
    ...course.map((lesson) => make("i", `${lesson.done ? "done" : ""} ${lesson.id === open ? "here" : ""}`)),
  );
  $("progress").textContent = `${done} of ${course.length} finished`;
  $("lessons").replaceChildren(
    ...course.map((lesson, index) => {
      const button = make("button", lesson.started ? "" : "new");
      const state = lesson.done ? "Finished" : lesson.started ? "Started" : "";
      button.append(make("b", "", String(index + 1)), make("span", "", lesson.title), make("small", "", state));
      if (lesson.id === open) button.setAttribute("aria-current", "true");
      button.onclick = () => choose(lesson).catch(report);
      const item = make("li");
      item.append(button);
      return item;
    }),
  );
  drawNext();
}

async function show(id: string) {
  if (id !== open) {
    view?.close();
    open = id;
    $("talk").replaceChildren();
    view = new ConversationView(id, $("talk"), drawNext);
  }
  showContents(false);
  draw();
  await view!.refresh();
  if (course.find((lesson) => lesson.id === id)?.done) $("talk").scrollTop = 0; // Reread it from the start.
}

async function choose(lesson: Lesson) {
  if (!lesson.started) await api.startLesson(lesson.id);
  await reloadCourse();
  await show(lesson.id);
}

export async function reloadCourse() {
  course = (await api.overview())?.course ?? [];
  draw();
}

/** Shows the course where the learner stopped, if it has started. */
export async function showLessons(lessons: Lesson[]) {
  course = lessons;
  const lesson = whereToContinue(lessons);
  if (lesson) await show(lesson.id);
}

export function connectCourse() {
  $("place").onclick = () => showContents(Boolean(contents.hidden));
  next.onclick = async () => {
    if (!open) return;
    next.disabled = true;
    try {
      const following = await api.finishLesson(open);
      await reloadCourse();
      if (following) await show(following);
    } catch (error) {
      drawNext();
      report(error);
    }
  };
}

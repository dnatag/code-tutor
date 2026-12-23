// The list of lessons, the lesson that is open, and the way to the next one. The agent plans the
// course and writes one lesson ahead while the learner reads.
import { api, type Lesson, type Progress } from "./api";
import { ConversationView } from "./conversation";
import { $, make, report } from "./dom";

const contents = $("contents");
const next = $<HTMLButtonElement>("next");
const states: Record<Progress, string> = {
  new: "",
  writing: "Being written",
  ready: "Ready",
  started: "Started",
  done: "Finished",
};
type Course = { lessons: Lesson[]; planning: boolean };
let course: Course = { lessons: [], planning: false };
let open: string | null = null;
let view: ConversationView | null = null;

/** The id of the lesson on the page, or null before the course starts. */
export const openLesson = () => open;

/** Where to continue: the first lesson that was started but not finished, or else the last finished one. */
export function whereToContinue(lessons: Lesson[]): Lesson | undefined {
  return (
    lessons.find((lesson) => lesson.progress === "started") ??
    lessons.findLast((lesson) => lesson.progress === "done")
  );
}

type Step = { text: string; does: "plan" | "finish" | null };

/** What the button under a lesson offers, or null when there is nothing left to do. */
export function nextStep({ lessons, planning }: Course, id: string): Step | null {
  const at = lessons.findIndex((lesson) => lesson.id === id);
  const following = lessons[at + 1];
  if (following) return { text: `Next lesson: ${following.title}`, does: "finish" };
  if (planning) return { text: "Planning the next lessons…", does: null };
  if (lessons.length === 1) return { text: "Plan the next lessons", does: "plan" };
  return lessons[at]?.progress === "done" ? null : { text: "Finish this lesson", does: "finish" };
}

/** What the agent is doing ahead of the learner. */
export function aheadOf({ lessons, planning }: Course, id: string): string {
  if (planning) return "Planning the rest";
  const following = lessons.findIndex((lesson) => lesson.id === id) + 1;
  const progress = lessons[following]?.progress;
  if (progress === "writing") return `Writing lesson ${following + 1}`;
  return progress === "ready" ? `Lesson ${following + 1} is ready` : "";
}

function showContents(shown: boolean) {
  contents.hidden = !shown;
  $("place").setAttribute("aria-expanded", String(shown));
  for (const id of ["talk", "say"]) $(id).hidden = shown;
  drawNext();
}

function drawNext() {
  const step = open ? nextStep(course, open) : null;
  const answering = view?.answering ?? true;
  // Before the first lesson is written there is nothing to go on from.
  next.hidden = !step || !contents.hidden || (answering && step.does === "plan");
  next.textContent = step?.text ?? "";
  next.disabled = answering || !step?.does;
}

function draw() {
  const { lessons, planning } = course;
  const at = lessons.findIndex((lesson) => lesson.id === open);
  const many = lessons.length > 1;
  const done = lessons.filter((lesson) => lesson.progress === "done").length;
  $("where").textContent = many ? `Lesson ${at + 1} of ${lessons.length}` : "Lesson 1";
  $("steps").replaceChildren(
    ...lessons.map((lesson) => make("i", `${lesson.progress} ${lesson.id === open ? "here" : ""}`)),
  );
  const ahead = open ? aheadOf(course, open) : "";
  $("ahead").textContent = ahead;
  $("ahead").classList.toggle("planning", planning || ahead.startsWith("Writing"));
  $("progress").textContent = many ? `${done} of ${lessons.length} finished` : "";
  const items = lessons.map((lesson, index) => {
    const button = make("button", lesson.progress);
    button.append(
      make("b", "", String(index + 1)),
      make("span", "", lesson.title || "A first look at the project"),
      make("small", "", states[lesson.progress]),
    );
    if (lesson.id === open) button.setAttribute("aria-current", "true");
    button.onclick = () => show(lesson.id).catch(report);
    const item = make("li");
    item.append(button);
    return item;
  });
  if (planning) items.push(make("li", "planning", "Choosing the next lessons"));
  $("lessons").replaceChildren(...items);
  drawNext();
}

async function show(id: string) {
  await api.openLesson(id);
  if (id !== open) {
    view?.close();
    open = id;
    $("talk").replaceChildren();
    view = new ConversationView(id, $("talk"), drawNext);
  }
  showContents(false);
  await Promise.all([reloadCourse(), view!.refresh()]);
  // A lesson that is already written is read from its start.
  if (!view!.answering && $("talk").querySelectorAll(".you").length === 1) $("talk").scrollTop = 0;
}

let reloads = 0;
export async function reloadCourse() {
  const turn = ++reloads;
  const overview = await api.overview();
  if (turn !== reloads) return; // A newer reload is on its way.
  course = { lessons: overview?.course ?? [], planning: overview?.planning ?? false };
  draw();
}

/** Shows the lesson where the learner stopped. False when the course hasn't started. */
export async function continueCourse(): Promise<boolean> {
  const lesson = whereToContinue(course.lessons);
  if (lesson) await show(lesson.id);
  return lesson !== undefined;
}

export function connectCourse() {
  $("place").onclick = () => showContents(Boolean(contents.hidden));
  next.onclick = async () => {
    const step = open && nextStep(course, open);
    if (!open || !step) return;
    next.disabled = true;
    try {
      if (step.does === "plan") {
        await api.planCourse();
      } else {
        const following = await api.finishLesson(open);
        if (following) await show(following);
      }
      await reloadCourse();
    } catch (error) {
      drawNext();
      report(error);
    }
  };
}

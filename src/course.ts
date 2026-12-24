// The list of lessons, the lesson that is open, and the way to the next one. The agent plans the
// course and writes one lesson ahead while the learner reads.
import { api, type ChangeInfo, type Lesson, type Progress } from "./api";
import { drawFiles } from "./change";
import { ConversationView } from "./conversation";
import { $, make, report } from "./dom";
import { firstWaypoint, forgetJourney, goTo } from "./journey";
import { currentPath, openFile } from "./code";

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
/** Parts of the project that the course leaves out, with the reason. */
let leftOut: string[] = [];
/** Set when the page shows the lesson about a change. */
let change: ChangeInfo | null = null;
let open: string | null = null;
let view: ConversationView | null = null;
/** Whether the first step of the open lesson has been shown in the code. */
let begun = false;

/** The id of the lesson on the page, or null before the course starts. */
export const openLesson = () => open;

/** Its number and title, such as `Lesson 2: Who calls add?`. */
export function openLessonName(): string {
  const at = course.lessons.findIndex((lesson) => lesson.id === open);
  const title = course.lessons[at]?.title;
  return title ? `Lesson ${at + 1}: ${title}` : `Lesson ${at + 1}`;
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
  for (const id of ["place", "to-lessons"]) $(id).setAttribute("aria-expanded", String(shown));
  for (const id of ["talk", "say"]) $(id).hidden = shown;
  drawNext();
}

function drawNext() {
  const step = open && !change ? nextStep(course, open) : null;
  const answering = view?.answering ?? true;
  // Before the first lesson is written there is nothing to go on from.
  next.hidden = !step || !contents.hidden || (answering && step.does === "plan");
  next.textContent = step?.text ?? "";
  next.disabled = answering || !step?.does;
}

function draw() {
  if (change) {
    drawFiles(change);
    drawNext();
    return;
  }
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
  $("ahead").classList.toggle("ready", ahead.endsWith("ready"));
  $("ahead").classList.toggle("planning", planning || ahead.startsWith("Writing"));
  $("progress").textContent = many ? `${done} of ${lessons.length} finished` : "";
  const items = lessons.map((lesson, index) => {
    const button = make("button", lesson.progress);
    const title = make("span", "", lesson.title || "A first look at the project");
    if (lesson.why) title.append(make("i", "", lesson.why));
    button.append(
      make("b", "", String(index + 1)),
      title,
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
  $("left-out").hidden = !leftOut.length;
  $("parts").replaceChildren(...leftOut.map((part) => make("li", "", part)));
  drawNext();
}

/** Shows the code of the lesson's first step, unless the learner is already reading code while the lesson is written. */
function begin() {
  if (!view || begun) return;
  if (view.answering) {
    begun = currentPath() !== null;
    return;
  }
  begun = true;
  const first = firstWaypoint();
  if (!first) return;
  goTo(first.number);
  openFile(first.place).catch(() => {}); // They didn't ask for it, so a file that is gone is no problem to report.
}

const whyOpen = () => course.lessons.find((lesson) => lesson.id === open)?.why ?? "";

function drawTalk() {
  drawNext();
  begin();
}

async function show(id: string) {
  await api.openLesson(id);
  if (id !== open) {
    view?.close();
    open = id;
    begun = false;
    forgetJourney();
    $("talk").replaceChildren();
    view = new ConversationView(id, $("talk"), drawTalk, whyOpen);
  }
  showContents(false);
  await reloadCourse(); // First, because the lesson says why it is in the course.
  await view!.refresh();
  // A lesson that is already written is read from its start.
  if (!view!.answering && $("talk").querySelectorAll(".you").length === 1) $("talk").scrollTop = 0;
}

let reloads = 0;
export async function reloadCourse() {
  const turn = ++reloads;
  const overview = await api.overview();
  if (turn !== reloads) return; // A newer reload is on its way.
  course = { lessons: overview?.course ?? [], planning: overview?.planning ?? false };
  leftOut = overview?.left_out ?? [];
  change = overview?.change ?? null;
  draw();
}

/** Shows the lesson where the learner stopped. False when the course hasn't started. */
export async function continueCourse(): Promise<boolean> {
  // Asked here, because a reload gives way to a newer one before it has an answer.
  const reading = (await api.overview())?.reading ?? null;
  if (reading) await show(reading);
  return reading !== null;
}

export function connectCourse() {
  for (const id of ["place", "to-lessons"]) $(id).onclick = () => showContents(Boolean(contents.hidden));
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

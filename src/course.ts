// The list of lessons, the lesson that is open, and the way to the next one. The agent plans the
// course and writes one lesson ahead while the learner reads.
import type { Problem } from "./bindings/Problem";
import { api, type ChangeInfo, type Lesson, type Overview } from "./api";
import { drawFiles } from "./change";
import { connectChoices, drawChoices, showOutdated } from "./choices";
import { ConversationView } from "./conversation";
import { $, make, report } from "./dom";
import { firstWaypoint, forgetJourney, goTo } from "./journey";
import { currentPath, openFile, refreshFile } from "./code";
import { t } from "./text";
import { answeredBy } from "./waiting";

const contents = $("contents");
const next = $<HTMLButtonElement>("next");
type Course = { lessons: Lesson[]; planning: boolean; planned: boolean };
let course: Course = { lessons: [], planning: false, planned: false };
let overview: Overview | null = null;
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
  return title ? t.lessonTitle(at + 1, title) : t.lessonNumber(at + 1);
}

type Step = { text: string; does: "plan" | "finish" | "choose" | null };

/** What the button under a lesson offers, or null when there is nothing left to do. */
export function nextStep({ lessons, planning, planned, offers = 0 }: Course & { offers?: number }, id: string): Step | null {
  const at = lessons.findIndex((lesson) => lesson.id === id);
  const following = lessons[at + 1];
  if (following) return { text: t.nextLesson(following.title), does: "finish" };
  if (planning) return { text: t.planningNext, does: null };
  if (!planned) return { text: t.planNext, does: "plan" };
  if (lessons[at]?.progress !== "done") return { text: t.finishLesson, does: "finish" };
  return offers ? { text: t.chooseAnother, does: "choose" } : null;
}

/** What the agent is doing ahead of the learner, and how that is shown. */
export function aheadOf({ lessons, planning }: Course, id: string): { text: string; look: "" | "planning" | "ready" } {
  if (planning) return { text: t.planningRest, look: "planning" };
  const following = lessons.findIndex((lesson) => lesson.id === id) + 1;
  const progress = lessons[following]?.progress;
  if (progress === "writing") return { text: t.writingLesson(following + 1), look: "planning" };
  return progress === "ready" ? { text: t.lessonReady(following + 1), look: "ready" } : { text: "", look: "" };
}

/** One after the other, so that the app never hears of closing the list before it was opened. */
let telling = Promise.resolve();
const tellChoosing = (open: boolean) => void (telling = telling.then(() => api.chooseLessons(open)).catch(report));

const seen = () => `looked over ${overview?.root}`;

function showContents(shown: boolean) {
  const wasShown = !contents.hidden;
  contents.hidden = !shown;
  // The list of lessons needs the room of the code. The files of a change are read beside it.
  document.body.classList.toggle("choosing", shown && !change);
  for (const id of ["divider", "source"]) $(id).hidden = shown && !change;
  for (const id of ["place", "to-lessons"]) $(id).setAttribute("aria-expanded", String(shown));
  for (const id of ["talk", "say"]) $(id).hidden = shown;
  if (shown && !change && course.lessons.length > 1) localStorage.setItem(seen(), "yes");
  // Nothing is written meanwhile, because they may change several things.
  if (wasShown !== shown && !change) tellChoosing(shown);
  if (shown && !wasShown) showOutdated([]);
  if (shown && !change) void lookForChanges();
  drawNext();
  // The button that they used may have gone.
  const held = document.activeElement;
  if (wasShown !== shown && (!held || held === document.body || held.closest("[hidden]"))) {
    $(shown ? "contents-title" : "to-lessons").focus();
  }
}

const currentStep = () => (open ? nextStep({ ...course, offers: overview?.offers.length }, open) : null);

function drawNext() {
  const step = change ? null : currentStep();
  const answering = view?.answering ?? true;
  // Before the first lesson is written there is nothing to go on from.
  next.hidden = !step || !contents.hidden || (answering && step.does === "plan");
  next.textContent = step?.text ?? "";
  next.disabled = answering || !step?.does;
  // While they read the first lesson, before the later ones are written.
  const isNew = !change && course.lessons.length > 1 && open === course.lessons[0]?.id && course.lessons[0]?.progress !== "done";
  $("look-over").hidden = !isNew || !contents.hidden || localStorage.getItem(seen()) !== null;
}

function draw() {
  if (change) {
    drawFiles(change);
    drawNext();
    return;
  }
  const { lessons } = course;
  const at = lessons.findIndex((lesson) => lesson.id === open);
  const many = lessons.length > 1;
  $("where").textContent = many ? t.lessonOf(at + 1, lessons.length) : t.lessonNumber(1);
  $("where").dataset.number = String(at + 1);
  $("steps").replaceChildren(
    ...lessons.map((lesson) => make("i", `${lesson.progress} ${lesson.id === open ? "here" : ""}`)),
  );
  const ahead = open ? aheadOf(course, open) : { text: "", look: "" };
  $("ahead").textContent = ahead.text;
  $("ahead").className = ahead.look;
  if (overview && !change) drawChoices(overview, open, (id) => void show(id).catch(report));
  drawNext();
}

/** For files that the learner didn't ask for. */
function ignoreMissingFile(error: unknown) {
  if ((error as Partial<Problem> | null)?.type !== "noFile") throw error;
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
  openFile(first.place).catch(ignoreMissingFile).catch(report);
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
    $("experiment").hidden = true; // It was about the other lesson.
    view = new ConversationView(id, $("talk"), drawTalk, whyOpen);
  }
  showContents(false);
  await reloadCourse();
  await view!.refresh();
  // A lesson that is already written is read from its start.
  if (!view!.answering && $("talk").querySelectorAll(".you").length === 1) $("talk").scrollTop = 0;
}

let reloads = 0;
export async function reloadCourse() {
  const turn = ++reloads;
  const news = await api.overview();
  if (turn !== reloads) return; // A newer reload is on its way.
  overview = news;
  if (news) answeredBy(news);
  course = { lessons: overview?.course ?? [], planning: overview?.planning ?? false, planned: overview?.planned ?? false };
  change = overview?.change ?? null;
  draw();
  // A check that has just ended makes a lesson right again.
  if (!change) lookOver().catch(report);
}

/** Shows the lesson where the learner stopped. False when the course hasn't started. */
export async function continueCourse(): Promise<boolean> {
  // Asked here, because a reload gives way to a newer one before it has an answer.
  const reading = (await api.overview())?.reading ?? null;
  if (reading) await show(reading);
  return reading !== null;
}

let looks = 0;
/** Marks the lessons in the open list whose code has changed. */
async function lookOver() {
  if (contents.hidden) return;
  const turn = ++looks;
  const outdated = await api.outdatedLessons();
  if (turn === looks) showOutdated(outdated);
}

/** Agents change the code while the learner reads. This asks no model, so it costs nothing. */
async function lookForChanges() {
  try {
    await lookOver();
    await view?.look();
    await refreshFile().catch(ignoreMissingFile);
  } catch (error) {
    report(error);
  }
}

export function connectCourse() {
  // They come back from the editor or the agent.
  addEventListener("focus", () => void (change || lookForChanges()));
  for (const id of ["place", "to-lessons"]) $(id).onclick = () => showContents(Boolean(contents.hidden));
  $("done-choosing").onclick = () => showContents(false);
  $("look-over").querySelector("button")!.onclick = () => showContents(true);
  connectChoices(reloadCourse);
  next.onclick = async () => {
    const step = currentStep();
    if (!open || !step) return;
    if (step.does === "choose") return showContents(true);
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

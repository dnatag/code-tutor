// The page with every course, and the way from one project to another.
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Course } from "./api";
import { ago } from "./change";
import { $, make, report } from "./dom";
import { pick } from "./picker";
import { connectLearner } from "./settings";

const FOLDER = "";
const COURSES = " ";
const FIRST_LOOK = "A first look at the project";

let courses: Course[] = [];
let kind: Kind = "All";

/** Does something that opens or closes a project. The page then starts clean. */
async function leaveFor(change: Promise<void>) {
  try {
    await change;
    location.reload();
  } catch (error) {
    report(error);
  }
}

const use = (path: string) => leaveFor(api.openProject(path));
const askForFolder = (title: string) => open({ directory: true, title });

async function chooseFolder() {
  const path = await askForFolder("Choose a project");
  if (path) await use(path);
}

async function findAgain({ name, root }: Course) {
  const path = await askForFolder(`Where is ${name} now?`);
  if (!path) return;
  await leaveFor(api.moveCourse(root, path));
  await reload(); // It may have moved although it couldn't be opened.
}

export const isFinished = ({ lessons }: Course) => lessons.length > 0 && lessons.every(({ done }) => done);

const kinds = {
  All: () => true,
  "In progress": (course: Course) => !isFinished(course),
  Finished: isFinished,
};
type Kind = keyof typeof kinds;

/** The place of the lesson to go on with: the one opened last, or else the first unfinished one. */
export function placeIn({ lessons, reading }: Course): number {
  const unfinished = lessons.findIndex(({ done }) => !done);
  return reading !== null && !lessons[reading]?.done ? reading : unfinished;
}

/** Where the learner is, in a few words. */
export function stateOf(course: Course): string {
  const { lessons, missing } = course;
  if (missing) return "Folder not found. Choose where it is now.";
  if (!lessons.length) return "Not started";
  if (isFinished(course)) return `Finished, ${lessons.length === 1 ? "1 lesson" : `${lessons.length} lessons`}`;
  const at = placeIn(course);
  return `Lesson ${at + 1}: ${lessons[at]!.title || FIRST_LOOK}`;
}

/** The courses that have every word in their name, folder or lessons. */
export function matching(all: Course[], text: string): Course[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return all.filter(({ root, lessons }) => {
    const texts = [root, ...lessons.map(({ title }) => title)].join("\n").toLowerCase();
    return words.every((word) => texts.includes(word));
  });
}

/** `done`, `here` or nothing, for every lesson. */
const progressOf = (course: Course) =>
  course.lessons.map(({ done }, index) => (done ? "done" : index === placeIn(course) ? "here" : ""));

function rowOf(course: Course) {
  const row = make("li", course.missing ? "missing" : isFinished(course) ? "finished" : "");
  const name = make("div");
  const button = make("button", "open", course.name);
  button.onclick = () => (course.missing ? findAgain(course) : use(course.root)).catch(report);
  name.append(button, make("small", "", course.root));
  const state = make("div");
  const steps = make("div", "steps");
  steps.setAttribute("aria-hidden", "true");
  steps.append(...progressOf(course).map((progress) => make("i", progress)));
  state.append(make("span", "", stateOf(course)), steps);
  const remove = make("button", "quiet icon");
  remove.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 6h18M19 6l-1 14H6L5 6M8 6V4h8v2M10 11v5M14 11v5" /></svg>';
  remove.title = `Remove the course on ${course.name}`;
  remove.setAttribute("aria-label", remove.title);
  remove.onclick = () => askToRemove(course);
  row.append(name, state, make("time", "", ago(course.used_at)), remove);
  return row;
}

function drawLatest(course: Course | undefined) {
  $("latest").hidden = !course;
  if (!course) return;
  const at = placeIn(course);
  const lesson = course.lessons[at]!;
  $("latest-where").textContent = `${course.name}, lesson ${at + 1} of ${course.lessons.length}`;
  $("latest-title").textContent = lesson.title || FIRST_LOOK;
  $("latest-why").textContent = lesson.why;
  $("continue").textContent = `Continue lesson ${at + 1}`;
  $("continue").onclick = () => use(course.root);
  const progress = progressOf(course);
  $("latest-lessons").replaceChildren(...course.lessons.map(({ title }, index) => make("li", progress[index], title || FIRST_LOOK)));
}

function draw() {
  const some = courses.length > 0;
  const text = $<HTMLInputElement>("find-course").value;
  $("first-time").hidden = some;
  $("shelf").classList.toggle("empty", !some);
  $("courses").hidden = !some;
  $("home-title").textContent = some ? "Your courses" : "Learn a codebase";
  $("open-folder").classList.toggle("primary", !some);
  const shown = matching(courses, text).filter(kinds[kind]);
  const started = courses.find((course) => !course.missing && course.lessons.length > 0 && !isFinished(course));
  drawLatest(text.trim() || kind !== "All" ? undefined : started);
  $("kinds").replaceChildren(
    ...(Object.keys(kinds) as Kind[]).map((name) => {
      const button = make("button", "quiet", `${name} ${courses.filter(kinds[name]).length}`);
      button.setAttribute("aria-pressed", String(name === kind));
      button.onclick = () => {
        kind = name;
        draw();
        // The buttons are new, so the focus goes to the same one again.
        $("kinds").querySelector<HTMLElement>('[aria-pressed="true"]')?.focus();
      };
      return button;
    }),
  );
  $("course-list").replaceChildren(...shown.map(rowOf));
  $("no-course").hidden = !some || shown.length > 0;
}

async function reload() {
  courses = await api.courses();
  draw();
}

/** The courses that can still come back, the last one removed at the end. */
const removed: Course[] = [];

function drawUndo() {
  const last = removed.at(-1);
  $("undo").hidden = !last;
  if (last) $("undo").querySelector("span")!.textContent = `Removed ${last.name}`;
}

async function undo() {
  const course = removed.at(-1);
  if (!course) return;
  const button = $("undo").querySelector("button")!;
  button.disabled = true; // Until it has worked, it can be tried again.
  try {
    await api.bringCourseBack(course.root);
    removed.pop();
    drawUndo();
    await reload();
  } finally {
    button.disabled = false;
  }
}

function askToRemove(course: Course) {
  const dialog = $<HTMLDialogElement>("removing");
  $("removing-title").textContent = `Remove the course on ${course.name}?`;
  $("keep-course").onclick = () => dialog.close();
  $("remove-course").onclick = async () => {
    dialog.close();
    try {
      await api.removeCourse(course.root);
      removed.push(course);
      drawUndo();
      await reload();
    } catch (error) {
      report(error);
    }
  };
  dialog.showModal();
}

export async function showHome() {
  $("home").hidden = false;
  $("open-folder").onclick = () => chooseFolder().catch(report);
  $("find-course").oninput = draw;
  $("undo").querySelector("button")!.onclick = () => undo().catch(report);
  await reload();
  const button = $<HTMLButtonElement>("home-background");
  button.disabled = true; // Saving would replace a file that couldn't be read.
  let profile = await api.profile();
  button.disabled = false;
  const drawProfile = () => {
    const known = profile.skills.filter(({ level }) => level === "well").map(({ name }) => name).join(", ") || profile.about;
    button.textContent = known ? `You know: ${known}` : "What do you know well?";
  };
  drawProfile();
  connectLearner(button, async () => ({ profile, stack: [], ideas: [], project: null, aim: null }), async (said) => {
    profile = await api.useProfile(said.profile);
    drawProfile();
  });
}

export function connectSwitcher(name: string) {
  const button = $<HTMLButtonElement>("project");
  button.textContent = name;
  $("to-courses").onclick = () => leaveFor(api.closeProject());
  const load = async () => {
    const here = (await api.courses()).filter(({ missing }) => !missing);
    const choices = here.map(({ name, root }) => ({ value: root, name: `${name} — ${root}` }));
    return { current: null, choices: [...choices, { value: COURSES, name: "All courses" }, { value: FOLDER, name: "Open a folder…" }] };
  };
  button.onclick = () =>
    pick(button, "Switch project", load, (path) => {
      if (path === COURSES) void leaveFor(api.closeProject());
      else if (path === FOLDER) chooseFolder().catch(report);
      else void use(path);
    });
}

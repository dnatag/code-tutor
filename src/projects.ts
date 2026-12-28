// The page with every course, and the way from one project to another.
import { open } from "@tauri-apps/plugin-dialog";
import { api, type Course, type Language } from "./api";
import { ago } from "./change";
import { $, make, report } from "./dom";
import { pick } from "./picker";
import { changeLanguage, connectLearner } from "./settings";
import { connectThemeMenu } from "./theme";
import { fillLanguages, language, t } from "./text";

const FOLDER = "";
const COURSES = " ";

let courses: Course[] = [];
let kind: Kind = "all";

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
  const path = await askForFolder(t.chooseProject);
  if (path) await use(path);
}

async function findAgain({ name, root }: Course) {
  const path = await askForFolder(t.whereIsNow(name));
  if (!path) return;
  await leaveFor(api.moveCourse(root, path));
  await reload(); // It may have moved although it couldn't be opened.
}

export const isFinished = ({ lessons }: Course) => lessons.length > 0 && lessons.every(({ done }) => done);

const kinds = {
  all: () => true,
  open: (course: Course) => !isFinished(course),
  finished: isFinished,
};
type Kind = keyof typeof kinds;

/** The place of the lesson to go on with: the one opened last, or else the first unfinished one. */
export function placeIn({ lessons, reading }: Course): number {
  return reading ?? lessons.findIndex(({ done }) => !done);
}

export function stateOf(course: Course): string {
  const { lessons, missing } = course;
  if (missing) return t.folderMissing;
  if (!lessons.length) return t.notStarted;
  if (isFinished(course)) return t.finishedLessons(lessons.length);
  const at = placeIn(course);
  return t.lessonTitle(at + 1, lessons[at]!.title || t.firstLook);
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
  remove.title = t.removeCourseOn(course.name);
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
  $("latest-where").textContent = t.lessonIn(course.name, at + 1, course.lessons.length);
  $("latest-title").textContent = lesson.title || t.firstLook;
  $("latest-why").textContent = lesson.why;
  $("continue").textContent = t.continueLesson(at + 1);
  $("continue").onclick = () => use(course.root);
  const progress = progressOf(course);
  $("latest-lessons").replaceChildren(...course.lessons.map(({ title }, index) => make("li", progress[index], title || t.firstLook)));
}

function draw() {
  const some = courses.length > 0;
  const text = $<HTMLInputElement>("find-course").value;
  $("first-time").hidden = some;
  $("shelf").classList.toggle("empty", !some);
  $("courses").hidden = !some;
  $("home-title").textContent = some ? t.yourCourses : t.learnCodebase;
  $("open-folder").classList.toggle("primary", !some);
  const shown = matching(courses, text).filter(kinds[kind]);
  const started = courses.find((course) => !course.missing && course.lessons.length > 0 && !isFinished(course));
  drawLatest(text.trim() || kind !== "all" ? undefined : started);
  $("kinds").replaceChildren(
    ...(Object.keys(kinds) as Kind[]).map((name) => {
      const button = make("button", "quiet", `${t.courseKinds[name]} ${courses.filter(kinds[name]).length}`);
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

async function showLeftovers() {
  const found = await api.leftovers();
  const lines = found.map((one) => {
    if (one.type === "notMoved") return make("p", "", t.notMoved(one.about.path, one.about.reason));
    return make("p", "", one.type === "link" ? t.unusedLink(one.about) : t.unusedFile(one.about));
  });
  $("leftovers").replaceChildren(...lines);
  $("leftovers").hidden = !lines.length;
}

async function reload() {
  courses = await api.courses();
  draw();
}

/** The courses that can still come back, the last one removed at the end. */
const removed: Course[] = JSON.parse(sessionStorage.getItem("removed") ?? "[]");
sessionStorage.removeItem("removed"); // Only for the reload after a change of language.

function drawUndo() {
  const last = removed.at(-1);
  $("undo").hidden = !last;
  if (last) $("undo").querySelector("span")!.textContent = t.removed(last.name);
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
  $("removing-title").textContent = t.removeCourseOnAsk(course.name);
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
  for (const id of ["home", "rail"]) $(id).hidden = false;
  for (const id of ["to-lessons", "changed"]) $(id).hidden = true; // They need a project.
  $("to-courses").setAttribute("aria-current", "page");
  $("background").onclick = () => $("home-background").click();
  connectThemeMenu();
  $("open-folder").onclick = () => chooseFolder().catch(report);
  $("find-course").oninput = draw;
  const menu = $<HTMLSelectElement>("home-language");
  fillLanguages(menu);
  menu.onchange = async () => {
    try {
      sessionStorage.setItem("removed", JSON.stringify(removed));
      await changeLanguage(menu.value as Language);
    } catch (error) {
      sessionStorage.removeItem("removed");
      menu.value = language;
      report(error);
    }
  };
  drawUndo();
  $("undo").querySelector("button")!.onclick = () => undo().catch(report);
  await showLeftovers();
  await reload();
  const button = $<HTMLButtonElement>("home-background");
  const both = [button, $<HTMLButtonElement>("background")];
  for (const one of both) one.disabled = true; // Saving would replace a file that couldn't be read.
  let profile = await api.profile();
  for (const one of both) one.disabled = false;
  const drawProfile = () => {
    const known = profile.skills.filter(({ level }) => level === "well").map(({ name }) => name);
    const what = known.length ? t.list(known) : profile.about;
    button.textContent = what ? t.youKnow(what) : t.whatDoYouKnowWell;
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
    return { current: null, choices: [...choices, { value: COURSES, name: t.allCourses }, { value: FOLDER, name: t.openFolder }] };
  };
  button.onclick = () =>
    pick(button, t.switchProject, load, (path) => {
      if (path === COURSES) void leaveFor(api.closeProject());
      else if (path === FOLDER) chooseFolder().catch(report);
      else void use(path);
    });
}

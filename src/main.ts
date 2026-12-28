import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type Overview } from "./api";
import { connectChanges } from "./changes";
import { connectCode, currentPath, drawWaypoints, openFile, setThreads } from "./code";
import { connectReply, followConversations, writtenIn } from "./conversation";
import { connectCourse, continueCourse, openLesson, reloadCourse } from "./course";
import { $, report } from "./dom";
import { followJourney, goTo, waypointOf } from "./journey";
import { placeOf } from "./links";
import { pick } from "./picker";
import { connectLab } from "./lab";
import { connectRebuild } from "./rebuild";
import { connectSwitcher, showHome } from "./projects";
import { LearnerForm } from "./learner";
import { language, languages, speak, t } from "./text";
import { savedTheme, showTheme } from "./theme";
import { aboutLearner, connectSettings, reloadSettings, saveLearner } from "./settings";

const reply = $<HTMLTextAreaElement>("reply");

let isChange = false;

function showStarted(started: boolean) {
  $("welcome").hidden = started;
  // The button for the next lesson shows itself when there is one.
  for (const id of ["place", "talk", "say", "to-lessons"]) $(id).hidden = !started;
  $("background").hidden = !started || isChange; // The welcome page asks for it.
  $("rebuild").hidden = !started;
}

function nameWindow(title: string) {
  document.title = title;
  getCurrentWindow().setTitle(title).catch(report);
}

async function showCourse(project: Overview) {
  for (const id of ["rail", "lesson", "divider", "source"]) $(id).hidden = false;
  isChange = project.change !== null;
  document.body.classList.toggle("about-change", isChange);
  nameWindow(`${project.name} · ${t.appName}`);
  $("welcome-title").textContent = t.learnProject(project.name);
  $("unprotected").hidden = project.sandboxed;
  followJourney(project.root, drawWaypoints);
  if (isChange) {
    $("to-lessons").querySelector("span")!.textContent = t.files;
    $("welcome-title").textContent = t.learnWhatChanged;
    $("welcome-text").textContent = t.welcomeChange;
    $("start").textContent = t.teachThisChange;
  }
  writtenIn(project.language);
  setThreads(project.threads);
  connectSwitcher(project.name);
  connectSettings(project);
  connectCode();
  connectReply($<HTMLFormElement>("say"), reply, openLesson);
  for (const button of document.querySelectorAll<HTMLButtonElement>(".ready-reply")) {
    // In the language of the course, or an agent that isn't told about languages would answer in another one.
    const text = languages[project.language][button.dataset.t as "lost" | "workItOut"];
    button.onclick = () => api.say(openLesson()!, text).catch(report);
  }
  connectLab();
  connectCourse();
  connectChanges(project.change);
  connectRebuild(project.change);

  const learner = project.course.length ? null : new LearnerForm($("knows"), await aboutLearner(), false);
  $<HTMLFormElement>("begin").onsubmit = async (event) => {
    event.preventDefault();
    try {
      if (learner) await saveLearner(learner.read());
      await api.startCourse();
      await showCourseSoFar();
    } catch (error) {
      report(error);
    }
  };
  await followConversations(async () => {
    await Promise.all([reloadCourse(), reloadSettings()]);
  });
  // There is nothing left to ask before a lesson that they have already chosen.
  if (project.change && !project.course.length && (project.profile.about || project.profile.skills.length) && project.sandboxed) await api.startCourse();
  await showCourseSoFar();
}

async function showCourseSoFar() {
  showStarted(await continueCourse());
}

const findFile = () =>
  pick($("open"), t.findFile, async () => ({
    current: currentPath(),
    choices: (await api.files()).map((file) => ({ value: file, name: file })),
  }), (path) => openFile({ path, line: 1, end: 1 }).catch(report));
$("open").onclick = findFile;
addEventListener("keydown", (event) => {
  if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "p" || $("source").hidden) return;
  event.preventDefault();
  void findFile();
});

document.addEventListener("click", (event) => {
  const link = (event.target as Element).closest("a");
  if (!link) return;
  event.preventDefault();
  const href = link.getAttribute("href") ?? "";
  const place = placeOf(href);
  if (place) {
    // What the agent reads meanwhile is no step of the lesson, and leaves the current one as it is.
    if (link.closest("#talk") && !link.closest(".working")) goTo(waypointOf(link));
    openFile(place).catch(report);
  }
  else if (/^https?:/.test(href)) openUrl(href).catch(report);
});

// Only in the build that the end-to-end tests use.
if (import.meta.env.MODE === "e2e") await import("@wdio/tauri-plugin");

showTheme(savedTheme());
// Before the rest, because everything after it says something.
speak(await api.language().catch(() => language));
nameWindow(t.appName);
try {
  const project = await api.overview();
  await (project ? showCourse(project) : showHome());
} catch (error) {
  report(error);
  await showHome();
}

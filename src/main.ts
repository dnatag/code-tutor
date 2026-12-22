import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type Overview } from "./api";
import { connectCode, currentPath, openFile, setThreads } from "./code";
import { connectReply, ConversationView, followConversations, LESSON } from "./conversation";
import { $, report } from "./dom";
import { placeOf } from "./links";
import { pick } from "./picker";
import { connectSwitcher, showHome } from "./projects";
import { connectSettings, saveBackground } from "./settings";

const reply = $<HTMLTextAreaElement>("reply");

function showStarted(started: boolean) {
  $("welcome").hidden = started;
  $("talk").hidden = !started;
  $("background").hidden = !started; // The welcome page asks for it.
  reply.disabled = !started;
}

async function showCourse(project: Overview) {
  for (const id of ["lesson", "divider", "source"]) $(id).hidden = false;
  document.title = `${project.name} · code-tutor`;
  $("subject").textContent = project.name;
  const knows = $<HTMLInputElement>("knows");
  knows.value = project.background;
  setThreads(project.threads);
  connectSwitcher(project.name);
  connectSettings(project);
  connectCode();
  connectReply($<HTMLFormElement>("say"), reply, LESSON);

  $<HTMLFormElement>("begin").onsubmit = async (event) => {
    event.preventDefault();
    try {
      await saveBackground(knows.value);
      await api.startCourse();
      showStarted(true);
    } catch (error) {
      report(error);
    }
  };
  showStarted(project.started);
  const lesson = new ConversationView(LESSON, $("talk"));
  await followConversations();
  await lesson.refresh();
}

const findFile = () =>
  pick($("open"), "Find a file", async () => ({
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
  if (place) openFile(place).catch(report);
  else if (/^https?:/.test(href)) openUrl(href).catch(report);
});

// Only in the build that the end-to-end tests use.
if (import.meta.env.MODE === "e2e") await import("@wdio/tauri-plugin");

try {
  const project = await api.overview();
  await (project ? showCourse(project) : showHome());
} catch (error) {
  report(error);
  await showHome();
}

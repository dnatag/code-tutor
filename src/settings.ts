// What the learner can choose: who answers, their background, and how the page is divided.
import { api, type Overview } from "./api";
import { $, report } from "./dom";
import { connectAssistants, nameOf } from "./assistants";

let overview: Overview;

function draw() {
  $("assistant").textContent = nameOf(overview);
}

/** Shows the agent and model in use, which may turn out to be another than the one asked for. */
export async function reloadSettings() {
  overview = (await api.overview()) ?? overview;
  draw();
}

export async function saveBackground(text: string) {
  overview.background = await api.useBackground(text);
}

export function connectSettings(project: Overview) {
  overview = project;
  draw();
  connectAssistants(() => overview, reloadSettings);

  const about = $<HTMLDialogElement>("about");
  const known = $<HTMLInputElement>("known");
  $("background").onclick = () => {
    known.value = overview.background;
    about.showModal();
  };
  $("cancel").onclick = () => about.close();
  $<HTMLFormElement>("change").onsubmit = async (event) => {
    event.preventDefault();
    try {
      await saveBackground(known.value);
    } catch (error) {
      report(error);
    }
    about.close(); // Also after a problem, whose message would be hidden behind the dialog.
  };
  connectLayout();
}

function connectLayout() {
  const code = $("code");
  const wrap = $<HTMLInputElement>("wrap");
  wrap.checked = localStorage.getItem("wrap") === "yes";
  wrap.onchange = () => {
    localStorage.setItem("wrap", wrap.checked ? "yes" : "no");
    code.classList.toggle("wrap", wrap.checked);
  };
  code.classList.toggle("wrap", wrap.checked);

  const divider = $("divider");
  let width = 0;
  const setWidth = (percent: number) => {
    width = Math.min(70, Math.max(18, percent));
    document.documentElement.style.setProperty("--lesson", `${width}vw`);
    localStorage.setItem("lesson", String(width));
  };
  setWidth(Number(localStorage.getItem("lesson") ?? 32));
  divider.onpointerdown = (event) => {
    divider.setPointerCapture(event.pointerId);
    divider.onpointermove = (move) => setWidth((move.clientX / innerWidth) * 100);
  };
  divider.onpointerup = () => (divider.onpointermove = null);
  divider.onkeydown = (event) => {
    if (event.key === "ArrowLeft") setWidth(width - 2);
    if (event.key === "ArrowRight") setWidth(width + 2);
  };
}

// What the learner can choose: who answers, what they know, and how the page is divided.
import { api, type Language, type Overview } from "./api";
import { reloadCourse } from "./course";
import { $, report } from "./dom";
import { connectAssistants, nameOf } from "./assistants";
import { LearnerForm, type About } from "./learner";
import { explain, fillLanguages, language } from "./text";
import { offerThemes, savedTheme, saveTheme } from "./theme";
import { answeredBy } from "./waiting";

let overview: Overview;

function draw() {
  $("assistant").textContent = nameOf(overview);
  answeredBy(overview);
}

/** Shows the agent and model in use, which may turn out to be another than the one asked for. */
export async function reloadSettings() {
  overview = (await api.overview()) ?? overview;
  draw();
}

/** What the form about the learner needs. A lesson about a change isn't a course, so nobody is asked what it is for. */
export async function aboutLearner(): Promise<About> {
  const { profile, aim, name, change, ideas } = (overview = (await api.overview()) ?? overview);
  return { profile, stack: await api.stack(), ideas, project: name, aim: change ? null : aim };
}

export async function saveLearner({ profile, aim }: ReturnType<LearnerForm["read"]>) {
  await api.useProfile(profile);
  if (aim) await api.useAim(aim);
}

export function connectSettings(project: Overview) {
  overview = project;
  draw();
  connectAssistants(() => overview, reloadSettings);

  connectLearner($("background"), aboutLearner, async (said) => {
    await saveLearner(said);
    await reloadCourse(); // The list of lessons asks about ideas that have no level.
  });
  connectLayout();
}

/** Loads the page again, because everything on it is in the old language. */
export async function changeLanguage(chosen: Language) {
  await api.useLanguage(chosen);
  location.reload();
}

export function connectLearner(
  button: HTMLElement,
  load: () => Promise<About>,
  save: (said: ReturnType<LearnerForm["read"]>) => Promise<void>,
) {
  const dialog = $<HTMLDialogElement>("about");
  const menu = $("about-language").querySelector("select")!;
  const problem = $("about-problem"); // In the dialog, which covers the usual place for problems.
  button.onclick = async () => {
    try {
      const form = new LearnerForm($("known"), await load(), true);
      fillLanguages(menu);
      offerThemes(dialog);
      $<HTMLFormElement>("change").onsubmit = async (event) => {
        event.preventDefault();
        const theme = savedTheme();
        try {
          await save(form.read());
          saveTheme();
          if (menu.value !== language) await changeLanguage(menu.value as Language);
          dialog.close();
        } catch (error) {
          saveTheme(theme);
          problem.textContent = explain(error); // The dialog stays open, so that nothing they wrote is lost.
        }
      };
      problem.textContent = "";
      dialog.showModal();
      dialog.scrollTop = 0;
    } catch (error) {
      report(error);
    }
  };
  $("cancel").onclick = () => dialog.close();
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
  setWidth(Number(localStorage.getItem("lesson") ?? 36));
  divider.onpointerdown = (event) => {
    divider.setPointerCapture(event.pointerId);
    divider.onpointermove = (move) => setWidth(((move.clientX - $("rail").offsetWidth) / innerWidth) * 100);
  };
  divider.onpointerup = () => (divider.onpointermove = null);
  divider.onkeydown = (event) => {
    if (event.key === "ArrowLeft") setWidth(width - 2);
    if (event.key === "ArrowRight") setWidth(width + 2);
  };
}

// Choosing which project to learn.
import { open } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { $, make, report } from "./dom";
import { pick } from "./picker";

const FOLDER = "";

async function use(path: string) {
  try {
    await api.openProject(path);
    location.reload(); // A new project starts with a clean page.
  } catch (error) {
    report(error);
  }
}

async function chooseFolder() {
  const path = await open({ directory: true, title: "Choose a project" });
  if (path) await use(path);
}

export async function showHome() {
  $("home").hidden = false;
  $("open-folder").onclick = () => chooseFolder().catch(report);
  const recent = await api.recentProjects();
  $("recent-title").hidden = recent.length === 0;
  $("recent").replaceChildren(
    ...recent.map(({ name, root }) => {
      const button = make("button", "", name);
      button.append(make("span", "", root));
      button.onclick = () => use(root);
      return button;
    }),
  );
}

export function connectSwitcher(name: string) {
  const button = $<HTMLButtonElement>("project");
  button.textContent = name;
  const load = async () => {
    const recent = await api.recentProjects();
    const choices = recent.map(({ name, root }) => ({ value: root, name: `${name} — ${root}` }));
    return { current: null, choices: [...choices, { value: FOLDER, name: "Open a folder…" }] };
  };
  button.onclick = () =>
    pick(button, "Switch project", load, (path) => (path === FOLDER ? chooseFolder().catch(report) : use(path)));
}

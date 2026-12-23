// Chooses a change to learn about, and says when the original of the open one has moved on.
import { api, type ChangeInfo, type ChangeLesson, type FoundChange, type Source } from "./api";
import { ago, sizeOf } from "./change";
import { $, make, report } from "./dom";
import { pick } from "./picker";

const dialog = $<HTMLDialogElement>("changes");
const list = $("found");
const status = $("looking");
let busy = false;
/** Counts openings of the dialog, so that a slow answer to an earlier one is dropped. */
let opening = 0;

/** In the dialog, which covers the usual place for problems. */
const complain = (error: unknown) => (status.textContent = String(error));

async function teach(source: Source, base: string | null) {
  if (busy) return;
  busy = true;
  status.textContent = "Copying the change, so that it stays still while you learn…";
  dialog.classList.add("busy");
  $<HTMLButtonElement>("close-changes").disabled = true;
  try {
    await api.teachChange(source, base);
    location.reload(); // Like another project: with a clean page.
  } catch (error) {
    report(error);
    dialog.close(); // The message would be hidden behind it.
  } finally {
    busy = false;
    dialog.classList.remove("busy");
    $<HTMLButtonElement>("close-changes").disabled = false;
  }
}

function foundRow(change: FoundChange, bases: string[]) {
  const row = make("li");
  const button = make("button", "change");
  const facts = [change.here ? "this folder" : "", sizeOf(change), ago(change.at)].filter(Boolean).join(" · ");
  button.append(make("b", "", change.name), make("small", "", facts));
  button.onclick = () => teach(change.source, null);
  const base = make("button", "quiet", change.base ? `since ${change.base}` : "not committed yet");
  base.title = "Compare it with another branch";
  base.onclick = () =>
    pick(
      base,
      "Compare with",
      async () => ({
        current: change.base,
        choices: bases.filter((name) => name !== change.name).map((name) => ({ value: name, name })),
      }),
      (name) => teach(change.source, name),
    );
  row.append(button, base);
  return row;
}

function lessonRow(lesson: ChangeLesson, openId: string | undefined) {
  const row = make("li");
  const button = make("button", "change");
  button.append(make("b", "", lesson.title), make("small", "", `${lesson.name} · ${ago(lesson.taken_at)}`));
  button.onclick = () =>
    lesson.id === openId ? dialog.close() : api.openChange(lesson.id).then(() => location.reload()).catch(complain);
  row.append(button);
  if (lesson.id === openId) {
    button.setAttribute("aria-current", "true");
    return row;
  }
  const remove = make("button", "quiet", "Delete");
  remove.onclick = async () => {
    // A second click, because the questions in it are gone too.
    if (remove.textContent === "Delete") {
      remove.textContent = "Really delete?";
      return;
    }
    try {
      await api.deleteChange(lesson.id);
      row.remove();
      $("taught-title").hidden = $("taught").childElementCount === 0;
    } catch (error) {
      complain(error);
    }
  };
  row.append(remove);
  return row;
}

async function choose(openId: string | undefined) {
  if (dialog.open) return;
  const mine = ++opening;
  list.replaceChildren();
  $("taught").replaceChildren();
  $("taught-title").hidden = true;
  status.textContent = "Looking for unfinished work…";
  dialog.showModal();
  try {
    const { found, bases, lessons } = await api.changes();
    if (mine !== opening) return;
    status.textContent = found.length
      ? "Pick the work you want to understand. You get one short lesson, with a diagram and the changed lines."
      : "There is no unfinished work to compare with an earlier version.";
    list.replaceChildren(...found.map((change) => foundRow(change, bases)));
    $("taught").replaceChildren(...lessons.map((lesson) => lessonRow(lesson, openId)));
    $("taught-title").hidden = lessons.length === 0;
  } catch (error) {
    if (mine === opening) complain(error);
  }
}

export function connectChanges(change: ChangeInfo | null) {
  $("changed").onclick = () => choose(change?.id);
  $("close-changes").onclick = () => dialog.close();
  dialog.oncancel = (event) => busy && event.preventDefault();
  if (!change) return;

  const back = $("to-project");
  back.hidden = false;
  back.onclick = () => api.openProject(change.project).then(() => location.reload()).catch(report);
  $("again").onclick = async () => {
    $<HTMLButtonElement>("again").disabled = true;
    try {
      await api.teachChange(change.source, change.base);
      location.reload();
    } catch (error) {
      $<HTMLButtonElement>("again").disabled = false;
      report(error);
    }
  };
  let looks = 0;
  const look = async () => {
    const mine = ++looks;
    const current = await api.changeIsCurrent();
    if (mine === looks) $("moved-on").hidden = current;
  };
  // The learner comes back from the editor or the agent.
  addEventListener("focus", () => look().catch(report));
  look().catch(report);
}

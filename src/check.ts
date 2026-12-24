// Says in a lesson whether its facts were checked, and what was wrong.
import { api, type FactCheck } from "./api";
import { make, report } from "./dom";

export function factCheckOf(lesson: string, check: FactCheck): HTMLElement {
  if (check.type === "running") {
    const row = make("div", "check working");
    row.append(make("span", "", "Checking the facts against the code"));
    return row;
  }
  if (check.type === "missing") {
    const row = make("div", "check");
    const button = make("button", "quiet", "Check the facts");
    button.onclick = () => {
      button.disabled = true;
      api.checkLesson(lesson).catch(report);
    };
    row.append(make("span", "", check.problem ? `The facts weren’t checked. ${check.problem}.` : "The facts weren’t checked."), button);
    return row;
  }
  const { corrections } = check;
  if (!corrections.length) {
    const right = make("div", "check right");
    right.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>';
    right.append("Checked against the code");
    return right;
  }
  const all = make("details", "check");
  const many = corrections.length === 1 ? "1 correction" : `${corrections.length} corrections`;
  all.append(make("summary", "", `Checked against the code, with ${many}`));
  const list = make("ul");
  for (const { says, because, instead, applied } of corrections) {
    const item = make("li");
    item.append(make("del", "", says), make("ins", "", instead), make("p", "", because));
    if (!applied) item.append(make("p", "unapplied", "This one couldn’t be put into the lesson, so the lesson still has the old words."));
    list.append(item);
  }
  all.append(list);
  // What the learner may still read wrong must not be hidden.
  all.open = corrections.some(({ applied }) => !applied);
  return all;
}

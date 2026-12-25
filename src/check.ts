// Says in a lesson whether its facts were checked, what was wrong, and whether the code has changed since.
import { api, type FactCheck, type Since } from "./api";
import { make, report } from "./dom";
import { placeOf } from "./links";
import { explain, t } from "./text";
import { keepTurning } from "./waiting";

const nameOf = (path: string) => path.split(/[\\/]/).at(-1)!;
const fileOf = (link: string) => nameOf(placeOf(link)?.path ?? link);
const filesOf = (links: string[]) => [...new Set(links.map(fileOf))];

/** What the learner should know about the code behind a lesson. Null when none of its files has changed. */
export function newsOf(since: Since | null): { text: string; outdated: boolean } | null {
  // It was written before the app kept what the code was like.
  if (!since) return { text: t.sinceUnknown, outdated: false };
  const { changed, gone, elsewhere } = since;
  if (changed.length || gone.length) return { text: t.outdated(filesOf(changed), filesOf(gone)), outdated: true };
  return elsewhere.length
    ? { text: t.changedElsewhere(elsewhere.map(nameOf)), outdated: false }
    : null;
}

/** The button is quiet unless something went wrong, because then it is the way out. */
function checker(lesson: string, name: string, look = "quiet") {
  const button = make("button", look, name);
  button.onclick = () => {
    button.disabled = true;
    api.checkLesson(lesson).catch((error) => {
      button.disabled = false;
      report(error);
    });
  };
  return button;
}

export function factCheckOf(lesson: string, check: FactCheck, since: Since | null): HTMLElement {
  if (check.type === "running") {
    const row = make("div", "check working");
    keepTurning(row);
    row.append(make("span", "", t.checkingFacts));
    return row;
  }
  const news = newsOf(since);
  const result = resultOf(lesson, check, news);
  if (!news) return result;
  const all = make("div", "checks");
  const row = make("div", `check ${news.outdated ? "outdated" : ""}`);
  row.append(make("span", "", news.text));
  // An unchecked lesson has a button already.
  if (check.type === "done") row.append(checker(lesson, t.checkAgain, news.outdated ? "" : "quiet"));
  all.append(...(news.outdated ? [row, result] : [result, row]));
  return all;
}

function resultOf(lesson: string, check: Exclude<FactCheck, { type: "running" }>, news: ReturnType<typeof newsOf>): HTMLElement {
  if (check.type === "missing") {
    const row = make("div", "check");
    const text = check.problem ? t.notCheckedBecause(explain(check.problem)) : t.notChecked;
    row.append(make("span", "", text), checker(lesson, t.checkFacts, check.problem ? "" : "quiet"));
    return row;
  }
  const { corrections, problem } = check;
  if (problem) {
    const both = make("div", "checks");
    const row = make("div", "check");
    row.append(make("span", "", t.lastCheckFailed(explain(problem))));
    // With changed code, there is a button already.
    if (!news) row.append(checker(lesson, t.checkAgain, ""));
    both.append(row, resultOf(lesson, { ...check, problem: null }, news));
    return both;
  }
  const outdated = news?.outdated ?? false;
  const checked = outdated ? t.checkedAsItWas : t.checked;
  if (!corrections.length) {
    // Green means that it is right, and nobody knows that now.
    if (outdated) return make("div", "check", checked);
    const right = make("div", "check right");
    right.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>';
    right.append(checked);
    return right;
  }
  const all = make("details", "check");
  all.append(make("summary", "", t.withCorrections(checked, corrections.length)));
  const list = make("ul");
  for (const { says, because, instead, applied } of corrections) {
    const item = make("li");
    item.append(make("del", "", says), make("ins", "", instead), make("p", "", because));
    if (!applied) item.append(make("p", "unapplied", t.notApplied));
    list.append(item);
  }
  all.append(list);
  // What the learner may still read wrong must not be hidden.
  all.open = corrections.some(({ applied }) => !applied);
  return all;
}

/** Marks the links of a lesson that lead to code which has changed or is gone. */
export function markOutdated(lesson: HTMLElement, since: Since | null) {
  const key = (link: string) => JSON.stringify(placeOf(link));
  const marks = [
    [since?.gone, t.fileGone],
    [since?.changed, t.linkOutdated],
  ] as const;
  for (const [links, title] of marks) {
    const those = new Set(links?.map(key));
    for (const link of lesson.querySelectorAll("a")) {
      if (!those.has(key(link.getAttribute("href") ?? ""))) continue;
      link.classList.add("outdated");
      link.title = title;
    }
  }
}

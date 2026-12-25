// Says in a lesson whether its facts were checked, what was wrong, and whether the code has changed since.
import { api, type FactCheck, type Since } from "./api";
import { make, report } from "./dom";
import { placeOf } from "./links";

const nameOf = (path: string) => path.split(/[\\/]/).at(-1)!;
const list = (names: string[]) =>
  names.length > 3 ? `${names.slice(0, 2).join(", ")} and ${names.length - 2} other files` : names.join(names.length === 2 ? " and " : ", ");
const fileOf = (link: string) => nameOf(placeOf(link)?.path ?? link);
const filesOf = (links: string[]) => list([...new Set(links.map(fileOf))]);

/** What the learner should know about the code behind a lesson. Null when none of its files has changed. */
export function newsOf(since: Since | null): { text: string; outdated: boolean } | null {
  // It was written before the app kept what the code was like.
  if (!since) return { text: "The app doesn’t know whether the code has changed since this lesson was written.", outdated: false };
  const { changed, gone, elsewhere } = since;
  const parts = [
    changed.length ? `The code it links to in ${filesOf(changed)} has changed since.` : "",
    gone.length ? `${filesOf(gone)} ${new Set(gone.map(fileOf)).size === 1 ? "is" : "are"} gone.` : "",
  ].filter(Boolean);
  if (parts.length) return { text: `This lesson may be out of date. ${parts.join(" ")}`, outdated: true };
  return elsewhere.length
    ? { text: `Since then, ${list(elsewhere.map(nameOf))} changed, but it seems that no code changed that this lesson links to.`, outdated: false }
    : null;
}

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
    row.append(make("span", "", "Checking the facts against the code"));
    return row;
  }
  const news = newsOf(since);
  const result = resultOf(lesson, check, news);
  if (!news) return result;
  const all = make("div", "checks");
  const row = make("div", `check ${news.outdated ? "outdated" : ""}`);
  row.append(make("span", "", news.text));
  // An unchecked lesson has a button already.
  if (check.type === "done") row.append(checker(lesson, "Check again", news.outdated ? "" : "quiet"));
  all.append(...(news.outdated ? [row, result] : [result, row]));
  return all;
}

function resultOf(lesson: string, check: Exclude<FactCheck, { type: "running" }>, news: ReturnType<typeof newsOf>): HTMLElement {
  if (check.type === "missing") {
    const row = make("div", "check");
    const text = check.problem ? `The facts weren’t checked. ${check.problem}.` : "The facts weren’t checked.";
    row.append(make("span", "", text), checker(lesson, "Check the facts"));
    return row;
  }
  const { corrections, problem } = check;
  if (problem) {
    const both = make("div", "checks");
    const row = make("div", "check");
    row.append(make("span", "", `The last check went wrong. ${problem}.`));
    // With changed code, there is a button already.
    if (!news) row.append(checker(lesson, "Check again"));
    both.append(row, resultOf(lesson, { ...check, problem: null }, news));
    return both;
  }
  const outdated = news?.outdated ?? false;
  const checked = outdated ? "Checked against the code as it was" : "Checked against the code";
  if (!corrections.length) {
    // Green means that it is right, and nobody knows that now.
    if (outdated) return make("div", "check", checked);
    const right = make("div", "check right");
    right.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>';
    right.append(checked);
    return right;
  }
  const all = make("details", "check");
  const many = corrections.length === 1 ? "1 correction" : `${corrections.length} corrections`;
  all.append(make("summary", "", `${checked}, with ${many}`));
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

/** Marks the links of a lesson that lead to code which has changed or is gone. */
export function markOutdated(lesson: HTMLElement, since: Since | null) {
  const key = (link: string) => JSON.stringify(placeOf(link));
  const marks = [
    [since?.gone, "This file is gone"],
    [since?.changed, "This code has changed since the lesson was written or checked"],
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

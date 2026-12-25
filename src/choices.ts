// The page where the learner chooses what to learn: the lessons of the course, and what else could be one. The agent
// only suggests. Closing the page starts the work on the next lesson.
import { api, type Angle, type Lesson, type Offer, type Overview, type Progress, type Refusal } from "./api";
import { $, make, report } from "./dom";
import { unratedOf } from "./learner";

const states: Record<Progress, string> = {
  new: "",
  writing: "Being written",
  ready: "Ready",
  started: "Started",
  done: "Finished",
};
/** The same names as in `course.rs`, with what each one means. */
const angles: Record<Angle, [string, string]> = {
  path: ["Main path", "What happens in ordinary use, from beginning to end"],
  core: ["Core", "Much of the other code depends on it"],
  risk: ["Risk", "A mistake there does real harm"],
  lasting: ["Hard to change", "A decision that is expensive to undo"],
  surprise: ["Surprise", "It doesn’t work as most people would expect"],
  new: ["New to you", "It uses something that you don’t know well"],
  asked: ["You asked", "It answers what you wanted to understand"],
};

type Shown = Pick<Overview, "course" | "offers" | "ideas" | "profile" | "search" | "planning">;
type Filter = Angle | Refusal | null;

let shown: Shown = { course: [], offers: [], ideas: [], profile: { skills: [], about: "" }, search: { state: "idle" }, planning: false };
let open: string | null = null;
let filter: Filter = null;
/** The lessons whose code has changed. */
let outdated: string[] = [];
/** The question that was sent, until its answer is here. */
let asked = "";

const isOpened = ({ progress }: Lesson) => progress === "started" || progress === "done";

/** Which ways a lesson can go. It never goes before one that the learner has opened. */
export function movesOf(course: Lesson[], at: number): { up: boolean; down: boolean } {
  const free = (index: number) => course[index] !== undefined && !isOpened(course[index]);
  return { up: free(at) && free(at - 1), down: free(at) && free(at + 1) };
}

/** The filters that have something to show, with how much. What the learner took off shows only under its own. */
export function filtersOf(offers: Offer[]): [Filter, number][] {
  const count = (matches: (offer: Offer) => boolean) => offers.filter(matches).length;
  const all: [Filter, number][] = [[null, count(({ refused }) => !refused)]];
  for (const angle of Object.keys(angles) as Angle[]) all.push([angle, count((one) => !one.refused && one.angle === angle)]);
  for (const refusal of ["skipped", "known"] as const) all.push([refusal, count(({ refused }) => refused === refusal)]);
  return all.filter(([one, number]) => one === null || number > 0);
}

/** Says which lessons come first, as their numbers. One that was skipped is named, and one that is known isn't. */
export function basisOf({ builds_on }: Pick<Lesson, "builds_on">, at: number, { course, offers }: Pick<Shown, "course" | "offers">): string {
  const numbers = course.flatMap(({ title }, index) => (builds_on.includes(title) ? [index] : []));
  const text = (some: number[]) => `lesson ${some.map((index) => index + 1).join(" and ")}`;
  const [before, after] = [numbers.filter((index) => index < at), numbers.filter((index) => index > at)];
  const skipped = offers.filter(({ title, refused }) => refused === "skipped" && builds_on.includes(title));
  return [
    before.length ? `Builds on ${text(before)}.` : "",
    after.length ? `Easier after ${text(after)}.` : "",
    ...skipped.map(({ title }) => `Builds on “${title}”, which you skipped.`),
  ].filter(Boolean).join(" ");
}

function reason(one: Lesson | Offer, at: number) {
  const { angle, why } = one;
  const line = make("p");
  if (angle) {
    const [name, meaning] = angles[angle];
    const tag = make("span", "tag", name);
    tag.title = meaning;
    line.append(tag);
  }
  line.append(why);
  const basis = basisOf(one, at, shown);
  if (basis) line.append(make("span", "basis", basis));
  return line;
}

/** A button that changes the course, and then gets the focus back, or gives it to the page's heading. */
function changer(text: string, label: string, change: () => Promise<void>, enabled = true) {
  const button = make("button", "", text);
  button.setAttribute("aria-label", label);
  button.disabled = !enabled;
  button.onclick = async () => {
    button.disabled = true;
    try {
      await change();
    } catch (error) {
      report(error);
    }
    // The events of the course draw only when the agent did something.
    await refresh().catch(report);
    // They may have gone on meanwhile, such as to the search box.
    const now = document.activeElement;
    if (now && now !== document.body && !now.matches("#contents button")) return;
    const again = [...document.querySelectorAll<HTMLButtonElement>("#contents button")];
    (again.find((one) => one.ariaLabel === label && !one.disabled) ?? $("contents-title")).focus();
  };
  return button;
}

let refresh = async () => {};

function drawLesson(lesson: Lesson, index: number, show: (id: string) => void) {
  const item = make("li", lesson.progress);
  const title = make("button", "title", lesson.title || "A first look at the project");
  title.onclick = () => show(lesson.id);
  const text = make("div");
  text.append(title, reason(lesson, index));
  item.append(make("b", "", String(index + 1)), text);
  if (lesson.id === open) item.setAttribute("aria-current", "true");
  const state = lesson.id === open ? "You are here" : states[lesson.progress];
  if (state) item.append(make("small", "", state));
  if (outdated.includes(lesson.id)) text.append(outdatedNote());
  if (!isOpened(lesson)) {
    const { up, down } = movesOf(shown.course, index);
    const tools = make("div", "tools");
    tools.append(
      changer("↑", `Move up: ${lesson.title}`, () => api.moveLesson(lesson.id, true), up),
      changer("↓", `Move down: ${lesson.title}`, () => api.moveLesson(lesson.id, false), down),
      changer("I know this", `I know this: ${lesson.title}`, () => api.refuseLesson(lesson.id, "known")),
      changer("Skip", `Skip: ${lesson.title}`, () => api.refuseLesson(lesson.id, "skipped")),
    );
    item.append(tools);
  }
  return item;
}

function drawOffer(offer: Offer) {
  const item = make("li");
  const text = make("div");
  text.append(make("strong", "", offer.title), reason(offer, shown.course.length));
  item.append(text, changer("Add", `Add: ${offer.title}`, () => api.addLesson(offer.id)));
  return item;
}

function draw(show: (id: string) => void) {
  const { course, offers, search, planning } = shown;
  const done = course.filter(({ progress }) => progress === "done").length;
  const left = course.length - done;
  $("progress").textContent = `${done} finished, ${left} to go. The agent suggested these. Change anything.`;
  const items = course.map((lesson, index) => drawLesson(lesson, index, show));
  if (planning) items.push(make("li", "planning", "Choosing the next lessons"));
  $("lessons").replaceChildren(...items);

  const unrated = unratedOf(shown.ideas, shown.profile.skills);
  $("ideas").hidden = !unrated.length;
  $("idea-names").textContent = unrated.map(({ name }) => name).join(", ");

  const filters = filtersOf(offers);
  if (!filters.some(([one]) => one === filter)) filter = null;
  $("angles").replaceChildren(
    ...filters.map(([one, count]) => {
      const text = one === null ? "All" : one === "skipped" ? "Skipped" : one === "known" ? "You know" : angles[one][0];
      const button = make("button", "quiet", `${text} ${count}`);
      button.setAttribute("aria-pressed", String(one === filter));
      button.onclick = () => {
        filter = one;
        draw(show);
        $("angles").querySelector<HTMLElement>("[aria-pressed=true]")?.focus();
      };
      return button;
    }),
  );
  $("angles").hidden = filters.length < 2;
  const matches = (offer: Offer) =>
    filter === "skipped" || filter === "known" ? offer.refused === filter : !offer.refused && (filter === null || offer.angle === filter);
  const choices = offers.filter(matches).map(drawOffer);
  $("offers").replaceChildren(...(choices.length || planning ? choices : [make("li", "note", "Nothing right now. Say above what interests you.")]));

  const running = search.state === "running";
  for (const id of ["find-lessons", "more-lessons"]) $<HTMLButtonElement>(id).disabled = running || planning;
  const news = $("search-news");
  news.className = running ? "planning" : "";
  news.textContent = running
    ? asked ? `Looking in the code for: ${asked}` : "Looking for more lessons"
    : search.state === "nothing" ? "The agent found no lesson for that. Try other words, or ask in a lesson."
    : search.state === "failed" ? `That didn’t work. ${search.problem}` : "";
}

export function connectChoices(reload: () => Promise<void>) {
  refresh = reload;
  const box = $<HTMLInputElement>("wish");
  const find = async (wish: string) => {
    asked = wish;
    filter = null;
    try {
      await api.findLessons(wish);
      await reload();
    } catch (error) {
      box.value ||= wish; // To try again.
      report(error);
    }
  };
  $<HTMLFormElement>("find-form").onsubmit = (event) => {
    event.preventDefault();
    const text = box.value.trim();
    if (!text) return box.focus();
    box.value = "";
    void find(text);
  };
  $("say-ideas").onclick = () => $("background").click();
  $("more-lessons").onclick = () => void find("");
}

/** Says which lessons may be out of date. */
export function showOutdated(lessons: string[]) {
  outdated = lessons;
  for (const old of document.querySelectorAll("#lessons .outdated")) old.remove();
  shown.course.forEach(({ id }, index) => {
    if (outdated.includes(id)) $("lessons").children[index]?.querySelector("div")?.append(outdatedNote());
  });
}
const outdatedNote = () => make("p", "outdated", "Its code has changed since. Open it to check it again.");

/** Draws the page again, with the lesson that is open. */
export function drawChoices(overview: Shown, lesson: string | null, show: (id: string) => void) {
  shown = overview;
  open = lesson;
  // Drawing replaces the buttons, also when only the agent did something.
  const held = document.activeElement?.closest<HTMLButtonElement>("#contents button");
  const nameOf = (button: HTMLButtonElement) => button.ariaLabel ?? button.textContent;
  draw(show);
  if (held && !held.isConnected) {
    [...document.querySelectorAll<HTMLButtonElement>("#contents button")].find((one) => nameOf(one) === nameOf(held))?.focus();
  }
}

// The code on the right: opening files, marking lines, and the questions under them.
import { findAgain, surroundings } from "./anchor";
import { api, type Definition, type Lines, type Numbers, type Question, type SourceFile, type Thread } from "./api";
import { connectReply, ConversationView } from "./conversation";
import { openLesson } from "./course";
import { $, make, report, sendOnEnter } from "./dom";
import { highlight } from "./highlight";
import { currentWaypoint, goTo, waypointsIn } from "./journey";
import type { Place } from "./links";
import { connectMap, drawMap, drawMarks, type Mark } from "./minimap";
import { pick } from "./picker";

const code = $("code");
const offer = $("offer");
const define = $<HTMLButtonElement>("define");
const hop = $<HTMLButtonElement>("hop");
const visited: { path: string; start: number; end: number; line: number }[] = [];
let threads: Thread[] = [];
/** The questions under the file that is open. */
let questions: ConversationView[] = [];
/** Where they are, for the map. */
let asked: { start: number; end: number; text: string; holder: HTMLElement }[] = [];
let current: SourceFile | null = null;
/** The marked rows, counted from 1. They are the lines of the file, unless it has removed lines between them. */
let selected: { start: number; end: number } | null = null;
let anchor = 0;
/** The questions that they folded. */
const folded = new Set<string>();
/** Whether the file has changed but isn't shown again, because they are typing. */
let behind = false;
/** The name in the selection for which the buttons were shown. */
let offered = "";

export const currentPath = () => current?.path ?? null;
export const setThreads = (all: Thread[]) => (threads = all);

const row = (line: number) => code.querySelector<HTMLElement>(`[data-line="${line}"]`);

/** What a row is called: its line in the new version, or in the old one when it was removed. */
const nameOf = (row: number, numbers: Numbers[] | null) => {
  const line = numbers?.[row - 1];
  return line ? (line.new ?? line.old ?? row) : row;
};
const span = (word: string, first: number, last: number) =>
  first === last ? `${word} ${first}` : `${word}s ${first}–${last}`;
export function rangeName(start: number, end: number, numbers: Numbers[] | null) {
  if (!numbers) return span("Line", start, end);
  const rows = numbers.slice(start - 1, end);
  const now = rows.flatMap((row) => row.new ?? []);
  const removed = rows.flatMap((row) => (row.new === null ? (row.old ?? []) : []));
  if (!removed.length) return span("Line", now[0]!, now.at(-1)!);
  if (!now.length) return `${span("Line", removed[0]!, removed.at(-1)!)} of the old version`;
  return `${span("Line", now[0]!, now.at(-1)!)} and old ${span("line", removed[0]!, removed.at(-1)!)}`;
}

/** The row with a line of the new version. A removed file only has old lines. */
export function rowOf(line: number, numbers: Numbers[] | null) {
  if (!numbers) return line;
  // The last one when the file is shorter than the link says.
  return exactRowOf(line, numbers) || numbers.findLastIndex((row) => row.new !== null || isRemoved(numbers)) + 1;
}
const isRemoved = (numbers: Numbers[]) => numbers.every((row) => row.new === null);
/** The same, but 0 when a change has no such line. */
export function exactRowOf(line: number, numbers: Numbers[] | null) {
  if (!numbers) return line;
  const removed = isRemoved(numbers);
  return numbers.findIndex((row) => (removed ? row.old : row.new) === line) + 1;
}

/** Whether old and new lines stand together. A file that is entirely new reads like any other. */
const isDiff = (numbers: Numbers[] | null) => numbers?.some((row) => row.old !== null) ?? false;
const signOf = ({ old, new: now }: Numbers) => (old === null ? "+" : now === null ? "-" : " ");

/** The first row of every run of changed lines. */
export function runsOf(numbers: Numbers[] | null): number[] {
  if (!numbers || !isDiff(numbers)) return [];
  const changed = numbers.map((row) => signOf(row) !== " ");
  return changed.flatMap((is, index) => (is && !changed[index - 1] ? [index + 1] : []));
}

/** The text of some rows, as the learner sees it. */
function quoteOf({ lines, numbers }: SourceFile, start: number, end: number) {
  const signs = isDiff(numbers) ? numbers! : null;
  return lines.slice(start - 1, end).map((text, index) => (signs ? signOf(signs[start - 1 + index]!) : "") + text).join("\n");
}

function mark(start: number, end: number) {
  selected = { start, end };
  for (const node of code.querySelectorAll<HTMLElement>(".row")) {
    const line = Number(node.dataset.line);
    node.classList.toggle("marked", line >= start && line <= end);
  }
}

export async function openFile({ path, line, end }: Place) {
  const file = await api.readFile(path);
  const start = rowOf(line, file.numbers);
  await show(file, start, end > line ? rowOf(end, file.numbers) : start);
}

/** Shows the open file as it is now, at the same place. Not while they are typing, because that would be lost. */
export async function refreshFile() {
  const old = current;
  if (!old) return;
  const file = await api.readFile(old.path);
  // It takes a moment, in which they can open another file or begin to type.
  const isTyping = () =>
    document.getElementById("asking") !== null ||
    [...code.querySelectorAll("textarea")].some((input) => input.value || input === document.activeElement);
  if (current !== old) return;
  const isSame = file.lines.join("\n") === old.lines.join("\n");
  // The steps know only the lines of the new version.
  behind = !isSame && isTyping();
  drawWaypoints();
  if (isSame || behind) return;
  const had = selected !== null;
  const { start, end } = selected ?? { start: 1, end: 1 };
  const found = findAgain(file.lines, { path: old.path, start, end, quote: quoteOf(old, start, end), diff: false, ...surroundings(old.lines, start, end) });
  const now = found ?? start;
  // What they are reading stays where it is when lines came above it.
  const heightOf = (line: number) => code.querySelector<HTMLElement>(`.row[data-line="${line}"]`)?.offsetTop ?? 0;
  const above = heightOf(start) - code.scrollTop;
  if (!(await show(file, now, now + end - start, false, () => current !== old || isTyping()))) return;
  code.scrollTop = heightOf(now) - above;
  if (had && found !== null) return;
  // Those lines are gone, and the ones that stand there now aren't what they looked at.
  selected = null;
  for (const row of code.querySelectorAll(".row.marked")) row.classList.remove("marked");
}

/** False when something `isInTheWay` once the file is ready, so that it isn't shown. */
async function show(file: SourceFile, start: number, end: number, remember = true, isInTheWay = () => false): Promise<boolean> {
  const pieces = await highlight(file.path, file.lines);
  if (isInTheWay()) return false;
  if (remember && current) {
    const { start, end } = selected ?? { start: 1, end: 1 };
    visited.push({ path: current.path, start, end, line: nameOf(start, current.numbers) });
  }
  drawTrail();
  for (const question of questions) question.close();
  questions = [];
  asked = [];
  current = file;
  behind = false;
  offer.hidden = true;
  showName(file.path);

  const diff = isDiff(file.numbers);
  const runs = runsOf(file.numbers);
  hop.hidden = !file.numbers;
  hop.disabled = runs.length === 0;
  hop.textContent = runs.length > 1 ? `Next of ${runs.length} changes` : diff ? "Show the change" : "New file";
  const rows = make("div");
  rows.id = "rows";
  file.lines.forEach((text, index) => {
    const node = make("div", "row");
    node.dataset.line = String(index + 1);
    const content = make("code");
    // An empty line still needs some text, so that it can be selected.
    content.append(...(text ? (pieces?.[index] ?? [text]) : ["\n"]));
    const number = make("b", "", String(nameOf(index + 1, file.numbers)));
    if (diff) {
      const sign = signOf(file.numbers![index]!);
      if (sign !== " ") node.classList.add(sign === "+" ? "added" : "removed");
      number.dataset.sign = sign;
    }
    node.append(number, content);
    rows.append(node);
  });
  code.replaceChildren(rows);
  drawMap(file.lines, diff ? file.numbers!.map(signOf) : null);
  drawWaypoints();
  code.scrollLeft = 0;
  if (file.lines.length === 0) return true;
  for (const thread of threads) if (thread.lines.path === file.path) showThread(thread);
  const last = Math.min(end, file.lines.length);
  mark(Math.min(start, last), last);
  row(Math.min(start, last))?.scrollIntoView({ block: "center" });
  return true;
}

function showName(path: string) {
  const at = path.lastIndexOf("/") + 1;
  $("path").replaceChildren(make("span", "folder", path.slice(0, at)), make("span", "", path.slice(at)));
}

/** Names the place that the back button returns to. */
function drawTrail() {
  const last = visited.at(-1);
  const trail = $("trail");
  $<HTMLButtonElement>("back").disabled = trail.hidden = !last;
  trail.textContent = last ? `${last.path.split("/").at(-1)}:${last.line}` : "";
}

/** Puts the numbers of the lesson's steps beside their lines. */
export function drawWaypoints() {
  if (!current) return;
  const focused = document.activeElement?.closest<HTMLElement>("#code .waypoint")?.textContent;
  for (const old of code.querySelectorAll(".waypoint")) old.remove();
  const { path, numbers } = current;
  for (const { number, place } of behind ? [] : waypointsIn(path)) {
    const at = row(exactRowOf(place.line, numbers))?.querySelector("b");
    if (!at) continue; // The file is shorter than the link says.
    const button = make("button", "waypoint", String(number));
    button.classList.toggle("here", number === currentWaypoint());
    button.setAttribute("aria-label", `Step ${number} of the lesson`);
    button.onclick = () => showStep(number, place);
    const others = at.querySelectorAll(".waypoint").length;
    button.style.setProperty("--others", String(others));
    at.append(button);
    if (focused === button.textContent) button.focus({ preventScroll: true });
  }
  drawPlaces();
}

/** Marks the lines of a step, and shows it in the lesson. */
function showStep(number: number, place: Place) {
  mark(rowOf(place.line, current!.numbers), rowOf(place.end, current!.numbers));
  goTo(number);
  document.querySelector(`.journey > [data-waypoint="${number}"]`)?.scrollIntoView({ block: "nearest" });
}

/** Shows the steps and the questions of this file on the map. */
function drawPlaces() {
  const { path, numbers, lines } = current!;
  const steps = waypointsIn(path).flatMap(({ number, place }): Mark[] => {
    const at = exactRowOf(place.line, numbers);
    if (at < 1 || at > lines.length) return [];
    const go = () => {
      showStep(number, place);
      row(at)?.scrollIntoView({ block: "center" });
    };
    const label = `Step ${number} of the lesson`;
    return [{ row: at, kind: "step", text: String(number), label, here: number === currentWaypoint(), go }];
  });
  const theirs = asked.map(({ start, end, text }): Mark => {
    const go = () => {
      mark(start, end);
      row(start)?.scrollIntoView({ block: "center" });
    };
    return { row: start, kind: "question", text: "?", label: `Your question about ${text}`, here: false, go };
  });
  drawMarks([...steps, ...theirs]);
}

/** Puts a box under a line, after any boxes that are already there. */
function place(line: number, box: HTMLElement) {
  const holder = make("div", "thread");
  holder.append(box);
  let after: Element = row(Math.min(line, current!.lines.length))!;
  while (after.nextElementSibling?.classList.contains("thread")) after = after.nextElementSibling;
  after.after(holder);
  return holder;
}

/** Where the lines of a question are now, and whether they are still the same. */
function placeNow(file: SourceFile, lines: Lines) {
  const { start, end, quote, diff } = lines;
  // A diff is a frozen copy, so its lines never move.
  if (diff) return { start, end, same: quoteOf(file, start, end) === quote };
  const now = findAgain(file.lines, lines);
  return now === null ? { start, end, same: false } : { start: now, end: now + end - start, same: true };
}

function showThread({ id, lines }: Thread) {
  const { start, end, same } = placeNow(current!, lines);
  const box = make("div", "box");
  const bar = make("div", "bar");
  const talk = make("div", "talk");
  const view = new ConversationView(id, talk);
  const fold = make("button", "quiet", "Fold");
  const remove = make("button", "quiet", "Remove");
  const form = make("form");
  const input = make("textarea");
  const submit = make("button", "", "Ask");
  submit.type = "submit";
  input.rows = 1;
  input.placeholder = "Ask a follow-up";
  input.setAttribute("aria-label", "Ask a follow-up");
  form.append(input, submit);
  bar.append(make("span", "", rangeName(start, end, current!.numbers)), fold, remove);
  box.append(bar);
  if (!same) {
    const changed = make("details", "changed");
    const warning = "This code has changed since you asked, so the answer may be about older lines.";
    changed.append(make("summary", "", `${warning} Show them`), make("pre", "", lines.quote));
    box.append(changed);
  }
  box.append(talk, form);
  const holder = place(end, box);
  const name = rangeName(start, end, current!.numbers);
  asked.push({ start, end, text: name.replace(/^Line/, "line"), holder });
  drawPlaces();
  bar.onclick = (event) => {
    if (!(event.target instanceof HTMLButtonElement)) mark(start, end);
  };
  const drawFold = () => {
    talk.hidden = form.hidden = folded.has(id);
    fold.textContent = talk.hidden ? "Show" : "Fold";
  };
  fold.onclick = () => {
    if (!folded.delete(id)) folded.add(id);
    drawFold();
  };
  drawFold();
  remove.onclick = async () => {
    try {
      await api.remove(id);
      threads = threads.filter((other) => other.id !== id);
      view.close();
      holder.remove();
      asked = asked.filter((other) => other.holder !== holder);
      drawPlaces();
    } catch (error) {
      report(error);
    }
  };
  connectReply(form, input, () => id);
  questions.push(view);
  view.refresh().catch(report);
  return holder;
}

/** Opens the question box under the marked lines. */
function askAbout() {
  if (!current || !selected) return;
  const { start, end } = selected;
  const { path } = current;
  const name = rangeName(start, end, current.numbers);
  const diff = isDiff(current.numbers);
  // As they are on the screen: the file itself may have changed since it was opened.
  const lines = { path, start, end, quote: quoteOf(current, start, end), diff, ...surroundings(current.lines, start, end) };
  offer.hidden = true;
  getSelection()?.removeAllRanges();
  document.getElementById("asking")?.closest(".thread")?.remove();

  const box = make("div", "box");
  const bar = make("div", "bar");
  const form = make("form");
  const input = make("textarea");
  const submit = make("button", "primary", "Ask");
  box.id = "asking";
  submit.type = "submit";
  submit.hidden = true;
  input.rows = 1;
  input.placeholder = "Type a question, or choose";
  input.setAttribute("aria-label", `Question about ${name}`);
  const ways = [
    wayTo("Summarize", { type: "summary" }),
    wayTo("Line by line", { type: "lineByLine" }),
    wayTo("Diagram", { type: "diagram" }),
  ];
  form.append(input, ...ways, submit);
  bar.append(make("span", "", name));
  box.append(bar, form);
  const holder = place(end, box);
  input.oninput = () => {
    submit.hidden = !input.value.trim();
    for (const way of ways) way.hidden = !submit.hidden;
  };
  input.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    holder.remove();
    code.focus();
  });
  sendOnEnter(input, form);
  form.onsubmit = (event) => {
    event.preventDefault();
    const text = input.value.trim();
    void ask(text ? { type: "own", text } : { type: "lineByLine" });
  };
  function wayTo(name: string, question: Question) {
    const way = make("button", "", name);
    way.type = "button";
    way.onclick = () => void ask(question);
    return way;
  }
  const allow = (allowed: boolean) => {
    for (const control of [input, submit, ...ways]) control.disabled = !allowed;
  };
  async function ask(question: Question) {
    if (input.disabled) return;
    allow(false);
    try {
      const thread = await api.explain(lines, question, openLesson());
      threads.push(thread);
      holder.remove();
      if (current?.path === path) showThread(thread).scrollIntoView({ block: "nearest" });
    } catch (error) {
      allow(true);
      report(error);
    }
  }
  holder.scrollIntoView({ block: "nearest" });
  input.focus({ preventScroll: true });
}

function lineAt(node: Node | null) {
  const element = node instanceof Element ? node : node?.parentElement;
  return Number(element?.closest<HTMLElement>(".row")?.dataset.line ?? 0);
}

/** Turns the text the learner dragged over into whole lines. */
function readSelection() {
  const selection = getSelection();
  if (!selection || selection.isCollapsed || !selection.rangeCount) return false;
  const range = selection.getRangeAt(0);
  const start = lineAt(range.startContainer);
  let end = lineAt(range.endContainer);
  if (!start || !end) return false;
  if (end > start && range.endOffset === 0) end--; // Ends before the first character of the next line.
  mark(start, end);
  return true;
}

const NAME = /[\p{L}_$][\p{L}\p{N}_$]*/gu;
/** The name around a position in a line of code. */
export const nameAt = (text: string, at: number) =>
  [...text.matchAll(NAME)].find(({ index, 0: name }) => index <= at && at <= index + name.length)?.[0] ?? null;

/** The name under the mouse, and its row. */
function nameUnder(event: MouseEvent) {
  const caret = document.caretRangeFromPoint(event.clientX, event.clientY);
  const text = (event.target as Element).closest(".row > code");
  if (!caret || !text?.contains(caret.startContainer)) return null;
  const before = document.createRange();
  before.setStart(text, 0);
  before.setEnd(caret.startContainer, caret.startOffset);
  const name = nameAt(text.textContent, before.toString().length);
  return name ? { name, row: lineAt(text) } : null;
}

/** Opens the place that defines a name, or a list when there are several. The back button returns to this row. */
async function goToDefinition(name: string, from: number) {
  const file = current;
  if (!file) return;
  offer.hidden = true;
  getSelection()?.removeAllRanges();
  mark(from, from);
  const found = await api.definitions(name, file.path);
  if (current !== file) return; // They have gone on.
  const others = found.filter(({ path, line }) => path !== file.path || rowOf(line, file.numbers) !== from);
  const open = ({ path, line }: Definition) => openFile({ path, line, end: line }).catch(report);
  if (!found.length) report(`No definition of ${name} found in this project. It may come from a library.`);
  else if (!others.length) report(`${name} is defined right here.`);
  else if (others.length === 1) await open(others[0]!);
  else {
    const choices = others.map(({ path, line, text }, index) => ({ value: String(index), name: `${path}:${line}  ${text}` }));
    await pick($("open"), `Definitions of ${name}`, async () => ({ current: null, choices }), (value) => open(others[Number(value)]!));
  }
}

const onMac = /Mac/.test(navigator.userAgent);
/** ⌘ on a Mac, where Ctrl and a click are a right-click, and Ctrl elsewhere. */
const wantsJump = (event: MouseEvent | KeyboardEvent) => (onMac ? event.metaKey : event.ctrlKey);

function connectJumps() {
  const backKey = onMac ? "⌘[" : "Alt+←";
  $("jump-key").textContent = onMac ? "⌘-click" : "Ctrl-click";
  $("back-key").textContent = backKey;
  $("find-key").textContent = onMac ? "⌘P" : "Ctrl+P";
  $("trail").onclick = () => $("back").click();
  $("back").title += ` (${backKey})`;
  code.addEventListener("click", (event) => {
    const under = wantsJump(event) && nameUnder(event);
    if (under) goToDefinition(under.name, under.row).catch(report);
  });
  define.onclick = () => {
    if (selected) goToDefinition(offered, selected.start).catch(report);
  };
  const showJump = (event: KeyboardEvent) => code.classList.toggle("jumping", wantsJump(event));
  addEventListener("keydown", (event) => {
    showJump(event);
    const back = onMac ? event.metaKey && event.key === "[" : event.altKey && event.key === "ArrowLeft";
    if (!back || document.querySelector("dialog[open]")) return;
    event.preventDefault();
    $("back").click();
  });
  addEventListener("keyup", showJump);
  addEventListener("blur", () => code.classList.remove("jumping"));
}

export function connectCode() {
  connectJumps();
  $("explain").onclick = askAbout;
  $("back").onclick = () => {
    const last = visited.pop();
    if (last) api.readFile(last.path).then((file) => show(file, last.start, last.end, false)).catch(report);
  };
  hop.onclick = () => {
    const runs = runsOf(current?.numbers ?? null);
    const next = runs.find((start) => start > (selected?.end ?? 0)) ?? runs[0];
    if (!next || !current) return;
    let end = next;
    while (end < current.lines.length && signOf(current.numbers![end]!) !== " ") end++;
    mark(next, end);
    row(next)?.scrollIntoView({ block: "center" });
  };
  connectMap();
  code.addEventListener("mousedown", (event) => {
    offer.hidden = true;
    const target = event.target as HTMLElement;
    if (event.button !== 0 || !target.matches(".row > b")) return;
    event.preventDefault();
    const line = lineAt(target);
    anchor = event.shiftKey && selected ? selected.start : line;
    const drag = (to: number) => to && mark(Math.min(anchor, to), Math.max(anchor, to));
    drag(line);
    const move = (over: MouseEvent) => drag(lineAt(over.target as Node));
    addEventListener("mousemove", move);
    addEventListener("mouseup", () => removeEventListener("mousemove", move), { once: true });
  });
  addEventListener("mouseup", (event) => {
    if (event.button !== 0 || offer.contains(event.target as Node)) return;
    const onNumber = event.target instanceof HTMLElement && event.target.matches(".row > b");
    // The browser clears an old selection only after this event.
    setTimeout(() => {
      if (!onNumber && !readSelection()) return;
      offered = onNumber ? "" : (getSelection()?.toString().trim() ?? "");
      define.hidden = !offered || nameAt(offered, 0) !== offered;
      offer.hidden = false;
      offer.style.left = `${Math.min(event.clientX + 8, innerWidth - (define.hidden ? 100 : 230))}px`;
      offer.style.top = `${Math.min(event.clientY + 12, innerHeight - 44)}px`;
    });
  });
  code.addEventListener("contextmenu", (event) => {
    const line = lineAt(event.target as Node);
    if (!line) return;
    event.preventDefault();
    if (!readSelection() && !(selected && line >= selected.start && line <= selected.end)) mark(line, line);
    askAbout();
  });
}

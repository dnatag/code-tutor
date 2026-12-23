// The code on the right: opening files, marking lines, and the questions under them.
import { api, type SourceFile, type Thread } from "./api";
import { connectReply, ConversationView } from "./conversation";
import { openLesson } from "./course";
import { $, make, report, sendOnEnter } from "./dom";
import { highlight } from "./highlight";
import type { Place } from "./links";

const code = $("code");
const explain = $<HTMLButtonElement>("explain");
const visited: Place[] = [];
let threads: Thread[] = [];
/** The questions under the file that is open. */
let questions: ConversationView[] = [];
let current: SourceFile | null = null;
let selected: { start: number; end: number } | null = null;
let anchor = 0;

export const currentPath = () => current?.path ?? null;
export const setThreads = (all: Thread[]) => (threads = all);

const row = (line: number) => code.querySelector<HTMLElement>(`[data-line="${line}"]`);
const rangeName = (start: number, end: number) => (start === end ? `Line ${start}` : `Lines ${start}–${end}`);

function mark(start: number, end: number) {
  selected = { start, end };
  for (const node of code.querySelectorAll<HTMLElement>(".row")) {
    const line = Number(node.dataset.line);
    node.classList.toggle("marked", line >= start && line <= end);
  }
}

export async function openFile({ path, line, end }: Place, remember = true) {
  const file = await api.readFile(path);
  const pieces = await highlight(file.path, file.lines);
  if (remember && current) visited.push({ path: current.path, line: selected?.start ?? 1, end: selected?.end ?? 1 });
  $<HTMLButtonElement>("back").disabled = visited.length === 0;
  for (const question of questions) question.close();
  questions = [];
  current = file;
  explain.hidden = true;
  showName(file.path);

  const rows = make("div");
  rows.id = "rows";
  file.lines.forEach((text, index) => {
    const node = make("div", "row");
    node.dataset.line = String(index + 1);
    const content = make("code");
    // An empty line still needs some text, so that it can be selected.
    content.append(...(text ? (pieces?.[index] ?? [text]) : ["\n"]));
    node.append(make("b", "", String(index + 1)), content);
    rows.append(node);
  });
  code.replaceChildren(rows);
  code.scrollLeft = 0;
  if (file.lines.length === 0) return;
  for (const thread of threads) if (thread.lines.path === file.path) showThread(thread);
  const last = Math.min(end, file.lines.length);
  mark(Math.min(line, last), last);
  row(Math.min(line, last))?.scrollIntoView({ block: "center" });
}

function showName(path: string) {
  const at = path.lastIndexOf("/") + 1;
  $("open").replaceChildren(make("span", "folder", path.slice(0, at)), make("span", "", path.slice(at)));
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

function showThread({ id, lines }: Thread) {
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
  bar.append(make("span", "", rangeName(lines.start, lines.end)), fold, remove);
  box.append(bar);
  if (current!.lines.slice(lines.start - 1, lines.end).join("\n") !== lines.quote) {
    const warning = "This code has changed since you asked, so the answer may be about older lines.";
    box.append(make("div", "changed", warning));
  }
  box.append(talk, form);
  const holder = place(lines.end, box);
  bar.onclick = (event) => {
    if (!(event.target instanceof HTMLButtonElement)) mark(lines.start, lines.end);
  };
  fold.onclick = () => {
    talk.hidden = form.hidden = !talk.hidden;
    fold.textContent = talk.hidden ? "Show" : "Fold";
  };
  remove.onclick = async () => {
    try {
      await api.remove(id);
      threads = threads.filter((other) => other.id !== id);
      view.close();
      holder.remove();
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
  // As they are on the screen: the file itself may have changed since it was opened.
  const quote = current.lines.slice(start - 1, end).join("\n");
  explain.hidden = true;
  getSelection()?.removeAllRanges();
  document.getElementById("asking")?.closest(".thread")?.remove();

  const box = make("div", "box");
  const bar = make("div", "bar");
  const form = make("form");
  const input = make("textarea");
  const submit = make("button", "", "Explain");
  box.id = "asking";
  submit.type = "submit";
  input.rows = 1;
  input.placeholder = "Press Enter to explain line by line, or type a question";
  input.setAttribute("aria-label", `Question about ${rangeName(start, end)}`);
  form.append(input, submit);
  bar.append(make("span", "", rangeName(start, end)));
  box.append(bar, form);
  const holder = place(end, box);
  input.oninput = () => (submit.textContent = input.value.trim() ? "Ask" : "Explain");
  input.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    holder.remove();
    code.focus();
  });
  sendOnEnter(input, form);
  form.onsubmit = async (event) => {
    event.preventDefault();
    if (submit.disabled) return;
    submit.disabled = input.disabled = true;
    try {
      const thread = await api.explain({ path, start, end, quote }, input.value, openLesson());
      threads.push(thread);
      holder.remove();
      if (current?.path === path) showThread(thread).scrollIntoView({ block: "nearest" });
    } catch (error) {
      submit.disabled = input.disabled = false;
      report(error);
    }
  };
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

export function connectCode() {
  explain.onclick = askAbout;
  $("back").onclick = () => {
    const last = visited.pop();
    if (last) openFile(last, false).catch(report);
  };
  code.addEventListener("mousedown", (event) => {
    explain.hidden = true;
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
    if (event.button !== 0 || event.target === explain) return;
    const onNumber = event.target instanceof HTMLElement && event.target.matches(".row > b");
    // The browser clears an old selection only after this event.
    setTimeout(() => {
      if (!onNumber && !readSelection()) return;
      explain.hidden = false;
      explain.style.left = `${Math.min(event.clientX + 8, innerWidth - 100)}px`;
      explain.style.top = `${Math.min(event.clientY + 12, innerHeight - 44)}px`;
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

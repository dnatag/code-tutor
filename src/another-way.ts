// Another way to write some lines, beside the code as it is. The learner chooses, and when they want the other way,
// their coding agent gets it as text, because the app changes no code.
import { api, type Conversation } from "./api";
import { make, report, sendOnEnter } from "./dom";
import { t } from "./text";

type Messages = Conversation["messages"];
interface Memory {
  /** The comparison that they chose from. */
  about: string;
  /** Which request it answers. */
  request: number;
  chosen: "a" | "b" | null;
  reason: string;
  /** What is unfolded. */
  open: Set<string>;
}
/** What they did with each question, because the box is made again when the file changes. */
const memories = new Map<string, Memory>();

const DIFF = /^\s*(`{3,}|~{3,})\s*diff\b/m;
const isRequest = ({ note }: Messages[number]) => note?.type === "anotherWay";
/** One that was stopped or failed has a note, and may miss its end. */
const isAnswer = ({ from, text, note }: Messages[number]) => from === "tutor" && !note && text.trim() !== "";

/**
 * The newest whole comparison in a conversation, with what the learner said for it. A later request that brought none
 * doesn't take it away. None when there is nothing to choose.
 */
export function comparisonIn(messages: Messages) {
  const first = messages.findIndex(isRequest);
  if (first < 0) return null;
  const at = messages.findLastIndex((message, index) => index > first && isAnswer(message) && DIFF.test(message.text));
  if (at < 0) return null;
  const request = messages.findLastIndex((message, index) => index < at && isRequest(message));
  const from = messages.findLastIndex((message, index) => index < at && message.from === "you");
  const next = messages.findIndex((message, index) => index > at && isRequest(message));
  const said = (start: number, end?: number) =>
    messages.slice(start, end).flatMap(({ from, text }) => (from === "you" && text ? [text] : [])).join("\n\n");
  return {
    request,
    from,
    at,
    text: messages[at]!.text.trim(),
    asked: said(request, at),
    // An answer in a few words may have changed B too.
    later: said(at + 1, next < 0 ? undefined : next),
    /** Whether something newer brought no comparison, so that they may take the buttons for its own. */
    isOlder: next >= 0 || messages.slice(at + 1).some(({ note }) => note && ["stopped", "failed", "unanswered"].includes(note.type)),
  };
}

/** Code in a fence that it can't close. */
export function fenced(code: string) {
  const longest = Math.max(2, ...[...code.matchAll(/`+/g)].map(([run]) => run.length));
  const fence = "`".repeat(longest + 1);
  return `${fence}\n${code}\n${fence}`;
}

const button = (name: string, onclick: () => void, className = "") => {
  const node = make("button", className, name);
  node.type = "button";
  node.onclick = onclick;
  return node;
};

/** What stands between the conversation about some lines and its reply box. `place` names the file and the lines. */
export class AnotherWay {
  readonly node = make("div", "another-way");
  private readonly start = button(t.anotherWay, () => this.ask());
  private readonly again = button(t.anotherWayAgain, () => this.ask(), "quiet");
  private readonly form = make("form", "wish");
  private readonly wish = make("textarea");
  private readonly compare = make("button", "primary", t.anotherWayCompare);
  private readonly ways = make("div", "ways");
  private readonly older = make("p", "older", t.anotherWayOlder);
  private readonly keep = button(t.anotherWayKeep, () => this.choose("a"));
  private readonly change = button(t.anotherWayChange, () => this.choose("b"));
  private readonly hand = make("div", "hand");
  private readonly reason = make("textarea");
  private readonly copy = button(t.anotherWayCopy, () => void this.copyPrompt(), "primary");
  private readonly prompt = make("pre");
  private readonly read = make("details");
  private readonly memory: Memory;
  private messages: Messages = [];
  private answering = true;
  private asking = false;
  private comparison: ReturnType<typeof comparisonIn> = null;
  private compared: HTMLDetailsElement | null = null;

  constructor(
    private readonly id: string,
    private readonly place: string,
    private readonly quote: string,
    private readonly talk: HTMLElement,
    private readonly reply: HTMLElement,
  ) {
    this.memory = memories.get(id) ?? { about: "", request: -1, chosen: null, reason: "", open: new Set() };
    memories.set(id, this.memory);
    this.start.classList.add("start");
    this.talk.tabIndex = -1; // The focus goes here when the form closes.

    this.compare.type = "submit";
    this.wish.rows = 2;
    this.wish.placeholder = t.anotherWayExample;
    this.wish.oninput = () => (this.compare.disabled = !this.wish.value.trim());
    this.wish.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && !event.isComposing) this.cancel();
    });
    sendOnEnter(this.wish, this.form);
    this.form.onsubmit = (event) => {
      event.preventDefault();
      if (this.wish.value.trim()) void this.send(this.wish.value.trim());
    };
    const label = make("label", "", t.anotherWayWish);
    label.append(this.wish);
    const send = make("div", "ways");
    send.append(this.compare, button(t.anotherWaySuggest, () => void this.send("")), button(t.cancel, () => this.cancel(), "quiet"));
    this.form.append(label, send);

    this.ways.role = "group";
    this.ways.setAttribute("aria-label", t.anotherWayChoose);
    this.ways.append(this.keep, this.change, this.again);

    this.reason.rows = 1;
    this.reason.className = "reason";
    this.reason.placeholder = t.anotherWayReason;
    this.reason.setAttribute("aria-label", t.anotherWayReason);
    this.reason.value = this.memory.reason;
    this.reason.oninput = () => {
      this.memory.reason = this.reason.value;
      this.draw();
    };
    this.prompt.tabIndex = 0;
    this.read.append(make("summary", "", t.anotherWayRead), this.prompt);
    this.hand.append(this.reason, this.copy, this.read);
    this.node.append(this.start, this.form, this.older, this.ways, this.hand);
    this.draw();
  }

  /** Follows the conversation, after each time that it was drawn. A later message can change the other way. */
  follow(messages: Messages, answering: boolean) {
    const nodes = [...this.talk.children] as HTMLElement[];
    const isFirst = this.messages.length === 0;
    const hasWaited = this.answering && !isFirst;
    this.messages = messages;
    this.answering = answering;
    this.comparison = comparisonIn(messages);
    const isNew = this.comparison !== null && this.memory.about !== this.comparison.text;
    if (isNew) {
      this.memory.about = this.comparison!.text;
      // What they say afterwards changes B, but another request is about a different one.
      if (this.memory.request !== this.comparison!.request) this.memory.reason = this.reason.value = "";
      this.memory.request = this.comparison!.request;
      this.memory.chosen = null;
      this.memory.open.clear();
    }
    this.fold(nodes);
    this.draw();
    // The view goes to the end, but they choose from the table, which comes first.
    const isLast = this.comparison?.at === messages.length - 1;
    if ((isNew && hasWaited) || (isFirst && isLast)) this.talk.scrollTop = 0;
  }

  /** Folds what came before the comparison, its diff, and all of it once they keep the code as it is. */
  private fold(nodes: HTMLElement[]) {
    const { comparison } = this;
    const first = this.messages.findIndex(isRequest);
    this.compared = null;
    if (first < 0) return;
    const diffs = nodes.slice(first).flatMap((node) => [...node.querySelectorAll<HTMLElement>("pre:has(> code.language-diff)")]);
    diffs.forEach((diff, index) => this.wrap(`diff ${index}`, t.anotherWayDiff, [diff]));
    // Until the comparison is complete, they can go on reading what is there.
    if (!comparison) return;
    const { from, at } = comparison;
    this.wrap("before", first === from ? t.anotherWayBefore : t.anotherWayEarlier, nodes.slice(0, from));
    this.compared = this.wrap("compared", t.anotherWayKept, nodes.slice(from, at + 1));
  }

  private wrap(name: string, title: string, nodes: HTMLElement[]) {
    const { open } = this.memory;
    const box = make("details", `folded ${name.split(" ")[0]}`);
    nodes[0]!.before(box);
    box.append(make("summary", "", title), ...nodes);
    box.open = open.has(name);
    box.ontoggle = () => {
      if (!box.isConnected) return; // The conversation was drawn again.
      if (box.open) open.add(name);
      else open.delete(name);
      this.draw();
    };
    return box;
  }

  private ask() {
    this.asking = true;
    this.draw();
    this.form.scrollIntoView({ block: "nearest" });
    this.wish.focus({ preventScroll: true });
  }

  private stopAsking() {
    this.asking = false;
    this.wish.value = "";
    this.draw();
  }

  private cancel() {
    this.stopAsking();
    (this.start.hidden ? this.again : this.start).focus();
  }

  private async send(wish: string) {
    this.stopAsking();
    this.answering = true;
    this.draw();
    this.talk.focus({ preventScroll: true });
    try {
      await api.anotherWay(this.id, wish);
    } catch (error) {
      this.answering = false;
      this.ask();
      this.wish.value = wish;
      this.draw();
      report(error);
    }
  }

  private choose(way: "a" | "b") {
    this.memory.chosen = way;
    this.memory.open.delete("compared");
    this.draw();
    if (way === "a") this.compared?.querySelector("summary")?.focus();
    else this.hand.scrollIntoView({ block: "nearest" });
  }

  private draw() {
    const { memory, comparison, asking, answering, compared } = this;
    const kept = memory.chosen === "a";
    if (compared) {
      compared.classList.toggle("kept", kept);
      compared.open = !kept || memory.open.has("compared");
    }
    this.start.hidden = asking || answering || comparison !== null || !this.messages.some(isAnswer);
    this.form.hidden = !asking;
    this.reply.hidden = asking;
    this.compare.disabled = !this.wish.value.trim();
    this.ways.hidden = asking || answering || !comparison || !compared?.open;
    this.older.hidden = this.ways.hidden || !comparison?.isOlder;
    this.keep.setAttribute("aria-pressed", String(kept));
    this.change.setAttribute("aria-pressed", String(memory.chosen === "b"));
    this.hand.hidden = asking || answering || !comparison || memory.chosen !== "b";
    this.node.hidden = [this.start, this.form, this.ways, this.hand].every((part) => part.hidden);
    if (!comparison) return;
    const { text, asked, later } = comparison;
    const prompt = t.anotherWayPrompt({ place: this.place, quote: fenced(this.quote), asked, later, reason: memory.reason.trim(), comparison: text });
    if (prompt === this.prompt.textContent) return;
    this.prompt.textContent = prompt;
    this.copy.textContent = t.anotherWayCopy; // What they copied is out of date.
  }

  private async copyPrompt() {
    try {
      await navigator.clipboard.writeText(this.prompt.textContent);
      this.copy.textContent = t.anotherWayCopied;
    } catch {
      // The page may not write to the clipboard, but they can.
      this.read.open = true;
      getSelection()?.selectAllChildren(this.prompt);
      this.copy.textContent = t.anotherWaySelected;
    }
  }
}

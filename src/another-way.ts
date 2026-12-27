// Another way to write some lines, beside the code as it is. The learner chooses, and when they want the other way,
// their coding agent gets it as text, because the app changes no code.
import { api, type Conversation } from "./api";
import { make, report, sendOnEnter } from "./dom";
import { t } from "./text";

type Messages = Conversation["messages"];
interface Memory {
  /** The comparison that they chose from. */
  about: string;
  chosen: "a" | "b" | null;
  reason: string;
  /** What is unfolded. */
  open: Set<string>;
}
/** What they did with each question, because the box is made again when the file changes. */
const memories = new Map<string, Memory>();

/** Where the newest request for another way is, or -1. */
const requestIn = (messages: Messages) => messages.findLastIndex(({ note }) => note?.type === "anotherWay");

/** The newest comparison in a conversation, with what the learner said before it. None when there is nothing to choose. */
export function comparisonIn(messages: Messages) {
  const from = requestIn(messages);
  if (from < 0) return null;
  // One that was stopped or failed has a note, and may miss its end.
  const at = messages.findLastIndex((message, index) => index > from && message.from === "tutor" && !message.note && message.text.includes("```diff\n"));
  if (at < 0) return null;
  const said = messages.slice(from, at).filter((message) => message.from === "you" && message.text);
  return { at, text: messages[at]!.text.trim(), asked: said.map(({ text }) => text).join("\n\n") };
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
  private readonly form = make("form", "wish");
  private readonly wish = make("textarea");
  private readonly compare = make("button", "primary", t.anotherWayCompare);
  private readonly ways = make("div", "ways");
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
    this.memory = memories.get(id) ?? { about: "", chosen: null, reason: "", open: new Set() };
    memories.set(id, this.memory);
    this.start.classList.add("start");

    this.compare.type = "submit";
    this.wish.rows = 2;
    this.wish.placeholder = t.anotherWayExample;
    this.wish.oninput = () => (this.compare.disabled = !this.wish.value.trim());
    this.wish.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && !event.isComposing) this.stopAsking();
    });
    sendOnEnter(this.wish, this.form);
    this.form.onsubmit = (event) => {
      event.preventDefault();
      if (this.wish.value.trim()) void this.send(this.wish.value.trim());
    };
    const label = make("label", "", t.anotherWayWish);
    label.append(this.wish);
    const send = make("div", "ways");
    send.append(this.compare, button(t.anotherWaySuggest, () => void this.send("")), button(t.cancel, () => this.stopAsking(), "quiet"));
    this.form.append(label, send);

    this.ways.role = "group";
    this.ways.setAttribute("aria-label", t.anotherWayChoose);
    this.ways.append(this.keep, this.change, button(t.anotherWayAgain, () => this.ask(), "quiet"));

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
    this.node.append(this.start, this.form, this.ways, this.hand);
    this.draw();
  }

  /** Follows the conversation, after each time that it was drawn. A later message can change the other way. */
  follow(messages: Messages, answering: boolean) {
    const nodes = [...this.talk.children] as HTMLElement[];
    const newest = requestIn(messages);
    // Until something has come, they can go on reading what is there.
    const isWaiting = newest >= 0 && !nodes.slice(newest + 1).some((node) => node.classList.contains("tutor"));
    const answered = isWaiting ? messages.slice(0, newest) : messages;
    const hasWaited = this.answering && this.messages.length > 0;
    this.messages = messages;
    this.answering = answering;
    this.comparison = comparisonIn(answered);
    const isNew = this.comparison !== null && this.memory.about !== this.comparison.text;
    if (isNew) {
      this.memory.about = this.comparison!.text;
      this.memory.chosen = null;
      this.memory.open.clear();
    }
    this.fold(answered, nodes);
    this.draw();
    // They followed it to its end, but they choose from the table, which comes first.
    if (isNew && hasWaited) this.talk.scrollTop = 0;
  }

  /** Folds what came before the comparison, its diff, and all of it once they keep the code as it is. */
  private fold(messages: Messages, nodes: HTMLElement[]) {
    const from = requestIn(messages);
    this.compared = null;
    if (from < 0) return;
    const isFirst = messages.findIndex(({ note }) => note?.type === "anotherWay") === from;
    this.wrap("before", isFirst ? t.anotherWayBefore : t.anotherWayEarlier, nodes.slice(0, from));
    const diffs = nodes.slice(from).flatMap((node) => [...node.querySelectorAll<HTMLElement>("pre:has(> code.language-diff)")]);
    diffs.forEach((diff, index) => this.wrap(`diff ${index}`, t.anotherWayDiff, [diff]));
    if (this.comparison) this.compared = this.wrap("compared", t.anotherWayKept, nodes.slice(from, this.comparison.at + 1));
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

  private async send(wish: string) {
    this.stopAsking();
    this.answering = true;
    this.draw();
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
    this.start.hidden = asking || answering || comparison !== null || !this.messages.some(({ from }) => from === "tutor");
    this.form.hidden = !asking;
    this.reply.hidden = asking;
    this.compare.disabled = !this.wish.value.trim();
    this.ways.hidden = asking || answering || !comparison || !compared?.open;
    this.keep.setAttribute("aria-pressed", String(kept));
    this.change.setAttribute("aria-pressed", String(memory.chosen === "b"));
    this.hand.hidden = asking || answering || !comparison || memory.chosen !== "b";
    this.node.hidden = [this.start, this.form, this.ways, this.hand].every((part) => part.hidden);
    if (!comparison) return;
    const { text, asked } = comparison;
    const prompt = t.anotherWayPrompt({ place: this.place, quote: fenced(this.quote), asked, reason: memory.reason.trim(), comparison: text });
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

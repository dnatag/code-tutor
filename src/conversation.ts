// One conversation on the page: a lesson, or a question under some lines.
import DOMPurify from "dompurify";
import { marked } from "marked";
import { api, type Conversation, type Language } from "./api";
import type { Answering } from "./bindings/Answering";
import { factCheckOf, markOutdated } from "./check";
import { drawingOf } from "./diagram";
import { make, report, sendOnEnter } from "./dom";
import { arrangeFlowcharts } from "./flowchart";
import { layOut } from "./lesson";
import { placeOf } from "./links";
import { language, noteText, t } from "./text";
import { WaitingRow } from "./waiting";

const shown = new Map<string, ConversationView>();

let written: Language = "en";
/** Says which language the course is in. It can be another than that of the page. */
export const writtenIn = (language: Language) => (written = language);

export class ConversationView {
  private refreshes = 0;
  /** What came while the page was asking for the whole conversation, which may be older. */
  private newest: Answering | null = null;
  private waiting: WaitingRow | null = null;
  private now: Conversation = { messages: [], live: null, check: null, since: null };

  constructor(
    private readonly id: string,
    private readonly view: HTMLElement,
    private readonly onDraw = () => {},
    /** For a lesson, why it is in the course. Its first answer is then laid out as a lesson. */
    private readonly why: (() => string) | null = null,
  ) {
    shown.set(id, this);
  }

  get answering() {
    return this.now.live !== null;
  }

  /** Stops following the conversation. */
  close() {
    this.refreshes++;
    shown.delete(this.id);
    this.wait(null);
  }

  async refresh() {
    const turn = ++this.refreshes;
    this.newest = null;
    const next = await api.conversation(this.id);
    if (turn !== this.refreshes) return; // A newer refresh is on its way.
    if (next.live && this.newest) next.live = this.newest;
    const asked = ({ messages }: Conversation) => messages.filter(({ from }) => from === "you").length;
    // What the learner has just said comes into view, wherever they were reading.
    const said = this.now.messages.length > 0 && asked(next) > asked(this.now);
    this.now = next;
    this.draw(said);
  }

  /** Draws a lesson again if its code has changed, and otherwise leaves the page alone. */
  async look() {
    const turn = this.refreshes;
    if (this.now.live) return;
    const next = await api.conversation(this.id);
    // Also the text, because its links follow the code each time it moves.
    const shown = ({ messages, since }: Conversation) => JSON.stringify([messages, since]);
    if (turn === this.refreshes && shown(next) !== shown(this.now)) await this.refresh();
  }

  grow(live: Answering) {
    this.newest = live;
    if (!this.now.live) return; // Late news about an answer that is already complete.
    this.now.live = live;
    this.draw();
  }

  /** One row for as long as an answer takes, because a new one would start its spinner again and lose a click. */
  private wait(live: Answering | null) {
    if (!live) {
      this.waiting?.end();
      this.waiting = null;
      return;
    }
    this.waiting ??= new WaitingRow(live.seconds, () => api.stop(this.id).catch(report));
    this.waiting.show(live);
  }

  private draw(toEnd = false) {
    const { view, now } = this;
    const place = view.scrollTop;
    const atEnd = toEnd || view.scrollHeight - view.scrollTop - view.clientHeight < 60;
    const nodes: HTMLElement[] = now.messages.map(({ from, text, note }) => {
      const said = note ? noteText(note, text) : "";
      // A question that was asked with a button has the same words in English.
      if (from === "you") return make("div", "you", said || text);
      const node = tutorSaid(text);
      if (said) {
        const own = [...tutorSaid(said).children] as HTMLElement[];
        for (const part of own) part.lang = language;
        node.append(...own);
      }
      return node;
    });
    if (now.live?.text) {
      const node = tutorSaid(now.live.text);
      for (const topic of node.querySelectorAll<HTMLButtonElement>("[data-topic]")) topic.disabled = true; // It may be half a sentence.
      nodes.push(node);
    }
    const tried = new Set(now.messages.filter(({ note }) => note?.type === "lab").map(({ text }) => text));
    for (const topic of nodes.flatMap((node) => [...node.querySelectorAll<HTMLElement>("[data-topic]")])) {
      topic.classList.toggle("done", tried.has(topic.dataset.topic!));
    }
    this.wait(now.live);
    const lesson = this.why && nodes.find((node) => node.classList.contains("tutor"));
    if (lesson) {
      layOut(lesson, this.why!(), now.check && factCheckOf(this.id, now.check, now.since));
      markOutdated(lesson, now.since);
    }
    const row = this.waiting?.node;
    for (const child of [...view.children]) if (child !== row) child.remove();
    view.prepend(...nodes);
    if (row && row.parentElement !== view) view.append(row);
    arrangeFlowcharts(view); // Without their height, the view would be too short to keep its place.
    view.scrollTop = atEnd ? view.scrollHeight : place;
    this.onDraw();
  }
}

// The sanitizer takes the `C:` of a Windows path for a protocol and drops the link, unless a slash comes first.
marked.use({
  walkTokens(token) {
    if (token.type === "link" && /^[a-z]:[\\/]/i.test(token.href)) token.href = `/${token.href}`;
  },
  extensions: [
    {
      // Markdown looks for a space or a punctuation mark around `**`. Chinese has no spaces, so `**要点：**先看` would
      // stay as it is.
      name: "strong",
      level: "inline",
      start: (text) => text.indexOf("**"),
      tokenizer(text, before) {
        const found = /^\*\*(?![\s*])((?:\\.|[^*\n`\\]|`[^`\n]*`|\*[^*\n]+\*(?!\*))+?)\*\*(?!\*)(.?)/u.exec(text);
        if (!found) return;
        const [all, words = "", next = ""] = found;
        // Then the second `**` begins something, as in `f(**a) 和 g(**b)`. Not a lookbehind, which old WebKit can't read.
        if (/[\s([{（【「“]$/.test(words)) return;
        if (!CHINESE.test((before.at(-1)?.raw.at(-1) ?? "") + words + next)) return;
        return { type: "strong", raw: all.slice(0, all.length - next.length), text: words, tokens: this.lexer.inlineTokens(words) };
      },
    },
  ],
});
const CHINESE = /[\p{Script=Han}\u3000-\u303f\uff00-\uffef“”‘’]/u;

export function tutorSaid(text: string) {
  const node = make("div", "tutor");
  node.lang = written;
  // The page finds its own elements by their ids.
  node.innerHTML = DOMPurify.sanitize(marked.parse(text, { async: false }), { FORBID_ATTR: ["id", "name"] });
  for (const link of node.querySelectorAll("a")) {
    link.classList.toggle("file", placeOf(link.getAttribute("href") ?? "") !== null);
  }
  for (const code of node.querySelectorAll("code.language-diff")) code.replaceChildren(...diffLines(code.textContent));
  for (const code of node.querySelectorAll("code.language-lab")) code.parentElement!.replaceWith(topicsOf(code.textContent));
  for (const code of node.querySelectorAll("code.language-diagram")) {
    const source = code.textContent.trim();
    // From Rust, which has checked it. While the agent is still writing it, there is nothing in it.
    const drawing = drawingOf(source);
    if (drawing) code.parentElement!.replaceWith(drawing);
    else if (!source) code.parentElement!.replaceWith(make("p", "drawing", t.drawing));
  }
  return node;
}

/** A button for each experiment that the agent suggests, and one for the learner's own. `lab.ts` opens them. */
function topicsOf(lines: string) {
  const list = make("div", "topics");
  for (const line of lines.split("\n")) {
    const topic = line.trim().replace(/^([-*]|\d+[.)])\s+/, "");
    if (!topic) continue;
    const button = make("button");
    button.type = "button";
    button.dataset.topic = topic;
    button.innerHTML = DOMPurify.sanitize(marked.parseInline(topic, { async: false }), { ALLOWED_TAGS: ["code", "em", "strong"], ALLOWED_ATTR: [] });
    list.append(button);
  }
  const own = make("button", "own", t.labOwn);
  own.type = "button";
  own.lang = language;
  own.dataset.topic = "";
  list.append(own);
  return list;
}

/** The lines of a diff, the removed and added ones in their colours. */
function diffLines(diff: string) {
  const lines = diff.replace(/\n$/, "").split("\n");
  return lines.map((line, at) => {
    // The two lines with file names begin with the same marks. A removed line can do that too, but never above an added one like it.
    const names = (line.startsWith("--- ") && lines[at + 1]?.startsWith("+++ ")) || (line.startsWith("+++ ") && lines[at - 1]?.startsWith("--- "));
    const kind = names ? "" : line.startsWith("+") ? "added" : line.startsWith("-") ? "removed" : "";
    return make("span", kind, `${line}\n`);
  });
}

/** Keeps every conversation on the page up to date, and says when the list of lessons changed. */
export function followConversations(onCourse: () => Promise<void>) {
  return api.onEvent((event) => {
    if (event.type === "course") {
      onCourse().catch(report);
      return;
    }
    if (event.type === "restored") {
      location.reload(); // The questions under the code are back too.
      return;
    }
    const view = shown.get(event.talk);
    if (event.type === "live") view?.grow(event.live);
    else view?.refresh().catch(report);
  });
}

/** Sends what is typed in `box` to the conversation that `talk` names. */
export function connectReply(form: HTMLFormElement, box: HTMLTextAreaElement, talk: () => string | null) {
  sendOnEnter(box, form);
  form.onsubmit = async (event) => {
    event.preventDefault();
    const text = box.value.trim();
    const id = talk();
    if (!text || !id) return;
    box.value = "";
    try {
      await api.say(id, text);
    } catch (error) {
      box.value ||= text;
      report(error);
    }
  };
}

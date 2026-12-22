// One conversation on the page: the lesson, or a question under some lines.
import DOMPurify from "dompurify";
import { marked } from "marked";
import { api, type Conversation } from "./api";
import { make, report, sendOnEnter } from "./dom";
import { placeOf } from "./links";

export const LESSON = "lesson";
const shown = new Map<string, ConversationView>();

export class ConversationView {
  private refreshes = 0;
  private now: Conversation = { messages: [], live: null };

  constructor(
    private readonly id: string,
    private readonly view: HTMLElement,
  ) {
    shown.set(id, this);
  }

  async refresh() {
    const turn = ++this.refreshes;
    const next = await api.conversation(this.id);
    if (turn !== this.refreshes) return; // A newer refresh is on its way.
    this.now = next;
    this.draw();
  }

  grow(text: string, doing: string) {
    if (!this.now.live) return; // Late news about an answer that is already complete.
    this.now.live = { text, doing };
    this.draw();
  }

  private draw() {
    const { view, now } = this;
    const atEnd = view.scrollHeight - view.scrollTop - view.clientHeight < 60;
    const nodes = now.messages.map(({ from, text }) => (from === "you" ? make("div", "you", text) : tutorSaid(text)));
    if (now.live) {
      if (now.live.text) nodes.push(tutorSaid(now.live.text));
      const working = make("div", "working");
      const stop = make("button", "quiet", "Stop");
      stop.onclick = () => api.stop(this.id).catch(report);
      working.append(make("span", "", now.live.doing), stop);
      nodes.push(working);
    }
    view.replaceChildren(...nodes);
    if (atEnd) view.scrollTop = view.scrollHeight;
  }
}

function tutorSaid(text: string) {
  const node = make("div", "tutor");
  node.innerHTML = DOMPurify.sanitize(marked.parse(text, { async: false }));
  for (const link of node.querySelectorAll("a")) {
    link.classList.toggle("file", placeOf(link.getAttribute("href") ?? "") !== null);
  }
  return node;
}

/** Forgets the questions under a file that is no longer shown. */
export function forgetQuestions() {
  for (const id of shown.keys()) if (id !== LESSON) shown.delete(id);
}
export const forget = (id: string) => shown.delete(id);

export function followConversations() {
  return api.onEvent((event) => {
    const view = shown.get(event.talk);
    if (event.type === "live") view?.grow(event.text, event.doing);
    else view?.refresh().catch(report);
  });
}

/** Sends what is typed in `box` to a conversation. */
export function connectReply(form: HTMLFormElement, box: HTMLTextAreaElement, talk: string) {
  sendOnEnter(box, form);
  form.onsubmit = async (event) => {
    event.preventDefault();
    const text = box.value.trim();
    if (!text) return;
    box.value = "";
    try {
      await api.say(talk, text);
    } catch (error) {
      box.value ||= text;
      report(error);
    }
  };
}

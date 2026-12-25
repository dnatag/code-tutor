// The line under an answer that is still being written: what the agent does, and how long it has taken.
import type { Answering } from "./bindings/Answering";
import type { Overview } from "./api";
import { make } from "./dom";
import { t } from "./text";

/** A short wait needs no clock. */
const PATIENCE = 10;

let agent = "";
/** Says who answers, by name. */
export function answeredBy(overview: Pick<Overview, "agents" | "agent">) {
  agent = overview.agents.find(({ value }) => value === overview.agent)?.name ?? overview.agent;
}

/** Lets a spinner that is drawn anew go on from where the last one was. */
export const keepTurning = (row: HTMLElement) => row.style.setProperty("--turned", `-${Math.round(performance.now())}ms`);

export class WaitingRow {
  readonly node = make("div", "working");
  private readonly what = make("span");
  private readonly clock = make("small");
  private began: number;
  private readonly timer = window.setInterval(() => this.tick(), 1000);
  private live: Answering | null = null;
  private drawn = "";

  constructor(seconds: number, stop: () => void) {
    this.began = performance.now() - seconds * 1000;
    const button = make("button", "quiet", t.stop);
    button.onclick = stop;
    this.what.role = "status"; // Without the clock, which a screen reader would read out every second.
    this.node.append(this.what, this.clock, button);
  }

  show(live: Answering) {
    this.live = live;
    // The page can miss the end of an answer when the next one begins at once. Seconds are rounded down.
    this.began = Math.max(this.began, performance.now() - (live.seconds + 1) * 1000);
    const { doing, reading } = live;
    const now = JSON.stringify([doing, reading, agent]);
    if (now !== this.drawn) {
      this.drawn = now;
      this.what.replaceChildren(...(reading ? linkTo(reading) : [t.doing(doing, agent)]));
    }
    this.tick();
  }

  end() {
    clearInterval(this.timer);
  }

  private tick() {
    const seconds = Math.floor((performance.now() - this.began) / 1000);
    // Once there is text, it shows by itself that the answer goes on.
    this.clock.hidden = seconds < PATIENCE || !this.live || this.live.text !== "";
    this.clock.textContent = t.seconds(seconds);
  }
}

/** The words with the name of the file as a link, wherever the language puts it. */
function linkTo({ path, line }: NonNullable<Answering["reading"]>) {
  const [before = "", after = ""] = t.readingFile("\n").split("\n");
  const link = make("a", "", path.split("/").at(-1));
  link.href = `${encodeURIComponent(path)}:${line}`;
  link.title = path;
  return [before, link, after];
}

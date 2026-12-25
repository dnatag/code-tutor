// Draws the sequence diagrams that Rust has read and checked. The steps are links to their code, in an ordinary list.
import type { Sequence } from "./api";
import { make } from "./dom";
import { t } from "./text";

export function sequenceOf({ parts, steps }: Sequence): HTMLElement {
  const figure = make("div", "diagram");
  figure.setAttribute("role", "group");
  figure.setAttribute("aria-label", t.sequenceDiagram);
  const canvas = make("div", "sequence");
  canvas.style.setProperty("--parts", String(parts.length));
  const names = make("div", "names");
  names.setAttribute("aria-hidden", "true"); // Every step says who takes part.
  names.append(...parts.map(({ label }) => make("b", "", label)));
  const down = parts.map((_, index) => {
    const line = make("div", "down");
    line.style.left = `${((index + 0.5) / parts.length) * 100}%`;
    return line;
  });
  const list = make("ol");
  list.append(...steps.map((step, index) => stepFor(parts, step, index + 1)));
  canvas.append(...down, names, list);
  // The names are out of sight at the end of a long one.
  if (steps.length > 5) canvas.append(names.cloneNode(true));
  figure.append(canvas);
  return figure;
}

function stepFor(parts: Sequence["parts"], { from, to, label, reply, link }: Sequence["steps"][number], number: number) {
  const at = (id: string) => parts.findIndex((part) => part.id === id);
  const [start, end] = [at(from), at(to)];
  // Something that the last part does by itself goes to its left, where there is room.
  const last = start === end && start > 0 && start === parts.length - 1;
  const way = start === end ? `self ${last ? "last" : ""}` : end < start ? "left" : "";
  const step = make(link ? "a" : "div", `step ${way} ${reply ? "reply" : ""}`);
  if (link) step.setAttribute("href", link);

  // Every part has two columns, and its line is between them.
  const middle = (part: number) => part * 2 + 2;
  const [left, right] = [Math.min(start, end), Math.max(start, end)];
  const reach = Math.min(middle(start) + 2, parts.length * 2 + 1);
  if (start !== end) step.style.gridColumn = `${middle(left)} / ${middle(right)}`;
  else step.style.gridColumn = last ? `${middle(start) - 2} / ${middle(start)}` : `${middle(start)} / ${reach}`;

  const text = make("span");
  const who = start === end ? parts[start]!.label : t.fromTo(parts[start]!.label, parts[end]!.label);
  text.append(make("b", "", `${number} `), make("span", "unseen", `${who}: `), label);
  const line = make("i");
  step.append(...(start === end ? [line, text] : [text, line]));
  const item = make("li");
  item.append(step);
  return item;
}

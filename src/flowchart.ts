// Draws the flowcharts that Rust has read and checked. Boxes are links to their code, so they are ordinary HTML, laid
// over the arrows.
import { graphlib, layout } from "@dagrejs/dagre";
import type { Flowchart } from "./api";
import { make } from "./dom";
import { language, t } from "./text";

type Point = { x: number; y: number };
const SVG = "http://www.w3.org/2000/svg";
/** The widths of a box and of the words on an arrow, tried in this order until the diagram fits. */
const WIDTHS = [[200, 110], [160, 110], [132, 110], [112, 90], [96, 90]] as const;
/** One that doesn't fit even then is drawn smaller. Below this it would be hard to read, so it can be scrolled instead. */
const SMALLEST = 0.5;
const arrangers = new WeakMap<Element, () => void>();
const tagOf = (state: "same" | "new" | "changed" | "removed") =>
  state === "same" ? "" : t.fileChanges[state === "new" ? "added" : state];

/** Finds places for boxes and labels of these sizes, from top to bottom. */
function arrange(diagram: Flowchart, sizeOf: (node: HTMLElement) => { width: number; height: number }, parts: Parts) {
  const graph = new graphlib.Graph({ multigraph: true });
  graph.setGraph({ rankdir: "TB", nodesep: 14, edgesep: 14, ranksep: 26, marginx: 2, marginy: 2 });
  for (const { id } of diagram.boxes) graph.setNode(id, sizeOf(parts.boxes.get(id)!));
  diagram.arrows.forEach(({ from, to }, index) => {
    const label = parts.labels[index];
    graph.setEdge(from, to, label ? { ...sizeOf(label), labelpos: "c" } : { width: 0, height: 0 }, String(index));
  });
  layout(graph);
  return graph;
}

type Parts = { boxes: Map<string, HTMLElement>; labels: (HTMLElement | null)[] };

/** A smooth line through the points, and the direction it ends in. */
export function pathThrough(points: Point[]): string {
  const [first, ...rest] = points;
  let path = `M${first!.x},${first!.y}`;
  rest.forEach((point, index) => {
    const next = rest[index + 1];
    if (!next) path += `L${point.x},${point.y}`;
    // Turns at each point in between, halfway to the next one.
    else path += `Q${point.x},${point.y} ${(point.x + next.x) / 2},${(point.y + next.y) / 2}`;
  });
  return path;
}

function head(points: Point[]): string {
  const [before, tip] = points.slice(-2) as [Point, Point];
  const angle = Math.atan2(tip.y - before.y, tip.x - before.x);
  const corner = (turn: number) =>
    `${tip.x - 8 * Math.cos(angle + turn)},${tip.y - 8 * Math.sin(angle + turn)}`;
  return `M${corner(0.45)}L${tip.x},${tip.y}L${corner(-0.45)}`;
}

function draw(kind: string, path: string) {
  const line = document.createElementNS(SVG, "path");
  line.setAttribute("class", kind);
  line.setAttribute("d", path);
  return line;
}

function boxFor(diagram: Flowchart, { id, label, decision, state, link }: Flowchart["boxes"][number]) {
  const box = make(link ? "a" : "div", `part ${state} ${decision ? "decision" : ""}`);
  if (link) box.setAttribute("href", link);
  if (tagOf(state)) {
    const tag = make("small", "", tagOf(state));
    tag.lang = language;
    box.append(tag);
  }
  box.append(make("span", "", label));
  // What the arrows show, for somebody who can't see them.
  const name = (other: string) => diagram.boxes.find((box) => box.id === other)?.label ?? other;
  const next = diagram.arrows.filter((arrow) => arrow.from === id);
  const leads = next.map((arrow) => (arrow.label ? `${arrow.label}: ${name(arrow.to)}` : name(arrow.to)));
  if (leads.length) box.append(make("span", "unseen", t.leadsTo(leads)));
  return box;
}

/** The diagram as an element that arranges itself for the width it gets. */
export function flowchartOf(diagram: Flowchart): HTMLElement {
  const figure = make("div", "diagram");
  figure.setAttribute("role", "group");
  figure.setAttribute("aria-label", t.flowchart);
  const canvas = make("div", "canvas");
  const lines = document.createElementNS(SVG, "svg");
  lines.setAttribute("aria-hidden", "true");
  const parts: Parts = {
    boxes: new Map(diagram.boxes.map((box) => [box.id, boxFor(diagram, box)])),
    labels: diagram.arrows.map(({ label }) => (label ? make("i", "", label) : null)),
  };
  for (const label of parts.labels) label?.setAttribute("aria-hidden", "true");
  canvas.append(lines, ...parts.boxes.values(), ...parts.labels.filter((label) => label !== null));
  figure.append(canvas);

  const put = (node: HTMLElement, { x, y }: Point) => {
    node.style.left = `${x - node.offsetWidth / 2}px`;
    node.style.top = `${y - node.offsetHeight / 2}px`;
  };
  let width = 0;
  const arrangeFor = (available: number) => {
    let graph = null;
    for (const [boxWidth, labelWidth] of WIDTHS) {
      for (const box of parts.boxes.values()) box.style.width = `${Math.min(boxWidth, available)}px`;
      for (const label of parts.labels) if (label) label.style.maxWidth = `${labelWidth}px`;
      graph = arrange(diagram, (node) => ({ width: node.offsetWidth, height: node.offsetHeight }), parts);
      if ((graph.graph() as { width: number }).width <= available) break;
    }
    const size = graph!.graph() as { width: number; height: number };
    canvas.style.width = `${size.width}px`;
    canvas.style.height = `${size.height}px`;
    const scale = Math.max(SMALLEST, Math.min(1, available / size.width));
    canvas.style.transform = scale < 1 ? `scale(${scale})` : "";
    // A transform doesn't change the room that the canvas takes.
    canvas.style.marginRight = scale < 1 ? `${(scale - 1) * size.width}px` : "";
    canvas.style.marginBottom = `${(scale - 1) * size.height}px`;
    for (const [id, box] of parts.boxes) put(box, graph!.node(id) as Point);
    const paths = diagram.arrows.flatMap(({ from, to, dashed }, index) => {
      const edge = graph!.edge(from, to, String(index)) as Point & { points: Point[] };
      if (parts.labels[index]) put(parts.labels[index], edge);
      return [draw(dashed ? "dashed" : "", pathThrough(edge.points)), draw("", head(edge.points))];
    });
    lines.replaceChildren(...paths);
  };
  const arrangeAgain = () => {
    const available = figure.clientWidth;
    if (!available || available === width) return;
    width = available;
    arrangeFor(available);
  };
  arrangers.set(figure, arrangeAgain);
  // Also runs once when the figure is put on the page, before it is painted, and once when it is taken away.
  new ResizeObserver((_, observer) => {
    if (!figure.isConnected) observer.disconnect();
    arrangeAgain();
  }).observe(figure);
  return figure;
}

/** Gives the flowcharts in `view` their height now, for somebody who is about to scroll it. */
export function arrangeFlowcharts(view: HTMLElement) {
  // Twice, because their height can bring back the scrollbar of `view`, which leaves less room.
  for (let time = 0; time < 2; time++) {
    for (const figure of view.querySelectorAll(".diagram")) arrangers.get(figure)?.();
  }
}

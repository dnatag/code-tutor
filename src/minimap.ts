// The whole file in small, beside the code: its shape, the part on the screen, the lesson's steps and the questions.
import { $, make } from "./dom";

/** A place to go to. Rows count from 1. */
export type Mark = { row: number; kind: "step" | "question"; text: string; label: string; here: boolean; go: () => void };
type Sign = "+" | "-" | " ";

const LINE = 3; // Pixels, at most.
const MARK = 20;
const WIDTH = 100; // Characters that fit.

const map = $("map");
const code = $("code");
const shape = $("map-shape");
const view = $("map-view");
const holder = $("map-marks");
let rows: HTMLElement[] = [];
let marks: Mark[] = [];
let watcher: ResizeObserver | null = null;

/** One path for each kind of line, so that a long file is still only three elements. */
export function shapeOf(lines: string[], signs: Sign[] | null): Record<Sign, string> {
  const paths = { "+": "", "-": "", " ": "" };
  lines.forEach((line, index) => {
    const text = line.replaceAll("\t", "    ").slice(0, WIDTH).trimEnd();
    const from = text.length - text.trimStart().length;
    if (text) paths[signs?.[index] ?? " "] += `M${from} ${index + 0.5}H${text.length}`;
  });
  return paths;
}

/** Moves marks apart that would cover each other, but no further than needed. `wanted` is in order. */
export function spread(wanted: number[], size: number, height: number): number[] {
  const gap = Math.min(size, height / Math.max(1, wanted.length));
  const places: number[] = [];
  for (const place of wanted) places.push(Math.max(place, (places.at(-1) ?? -gap) + gap));
  let limit = height - gap;
  for (let index = places.length - 1; index >= 0; index--) {
    places[index] = Math.max(0, Math.min(places[index]!, limit));
    limit = places[index]! - gap;
  }
  return places;
}

const heightNow = () => Math.min(map.clientHeight, rows.length * LINE);

/** Draws the file that has just been opened. */
export function drawMap(lines: string[], signs: Sign[] | null) {
  rows = [...code.querySelectorAll<HTMLElement>(".row")];
  map.hidden = rows.length === 0;
  watcher?.disconnect();
  for (const node of [map, $("rows")]) watcher?.observe(node);
  const names = { "+": "added", "-": "removed", " ": "same" };
  const svg = shape.querySelector("svg")!;
  svg.setAttribute("viewBox", `0 0 ${WIDTH} ${Math.max(1, lines.length)}`);
  const paths = shapeOf(lines, signs);
  svg.replaceChildren(
    ...([" ", "+", "-"] as const).map((sign) => {
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("class", names[sign]);
      path.setAttribute("d", paths[sign]);
      return path;
    }),
  );
  arrange();
}

export function drawMarks(all: Mark[]) {
  marks = all.toSorted((a, b) => a.row - b.row);
  const focused = [...holder.children].indexOf(document.activeElement as Element);
  holder.replaceChildren(
    ...marks.map(({ kind, text, label, here, go }) => {
      const button = make("button", kind, text);
      button.type = "button";
      button.classList.toggle("here", here);
      button.title = label;
      button.setAttribute("aria-label", label);
      button.onclick = go;
      return button;
    }),
  );
  if (focused >= 0) (holder.children[focused] as HTMLElement | undefined)?.focus({ preventScroll: true });
  arrange();
}

function arrange() {
  const height = heightNow();
  shape.style.height = `${height}px`;
  const middle = ({ row }: Mark) => ((row - 0.5) / rows.length) * height - MARK / 2;
  const places = spread(marks.map(middle), MARK, map.clientHeight);
  [...holder.children].forEach((button, index) => ((button as HTMLElement).style.top = `${places[index]}px`));
  showView();
}

/** The number of rows that end above a place in the code. */
function rowsAbove(y: number) {
  let low = 0;
  let high = rows.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (rows[middle]!.offsetTop + rows[middle]!.offsetHeight <= y) low = middle + 1;
    else high = middle;
  }
  return low;
}

function showView() {
  if (!rows.length) return;
  const scale = heightNow() / rows.length;
  const top = code.scrollTop;
  const first = Math.min(rowsAbove(top), rows.length - 1);
  const last = Math.min(rowsAbove(top + code.clientHeight), rows.length - 1);
  view.style.top = `${first * scale}px`;
  view.style.height = `${Math.max(8, (last + 1 - first) * scale)}px`;
}

export function connectMap() {
  code.addEventListener("scroll", showView);
  // The window has another size, or a box under a line has.
  watcher = new ResizeObserver(arrange);
  const goTo = ({ clientY }: PointerEvent) => {
    const at = Math.floor(((clientY - shape.getBoundingClientRect().top) / heightNow()) * rows.length);
    rows[Math.max(0, Math.min(at, rows.length - 1))]?.scrollIntoView({ block: "center" });
  };
  map.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !rows.length || (event.target as Element).closest("button")) return;
    event.preventDefault();
    map.setPointerCapture(event.pointerId);
    goTo(event);
  });
  map.addEventListener("pointermove", (event) => map.hasPointerCapture(event.pointerId) && goTo(event));
}

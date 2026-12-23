import DOMPurify from "dompurify";
import type { Diagram } from "./api";
import { flowchartOf } from "./flowchart";
import { placeOf } from "./links";
import { sequenceOf } from "./sequence";

type Flowchart = Extract<Diagram, { boxes: unknown }>;
type Sequence = Extract<Diagram, { steps: unknown }>;

/** Draws what Rust has read and checked. Null for any other text, because an agent may use the same name for a code
 *  block of its own. */
export function drawingOf(text: string): HTMLElement | null {
  try {
    const { boxes, arrows, parts, steps } = JSON.parse(text) as Partial<Flowchart & Sequence>;
    if (boxes && arrows && fits(boxes, arrows, boxes)) return flowchartOf({ boxes, arrows });
    if (parts && steps && fits(parts, steps, steps)) return sequenceOf({ parts, steps });
  } catch {
    // Not from Rust.
  }
  return null;
}

type Way = { from: string; to: string };
/** Whether everything leads from and to something that is there, and links only to code. */
function fits(places: { id: string }[], ways: Way[], linked: { link: string | null }[]) {
  const ids = new Set(places.map(({ id }) => id));
  return (
    ids.size > 0 &&
    !ids.has("") &&
    ways.every(({ from, to }) => ids.has(from) && ids.has(to)) &&
    linked.every(({ link }) => link === null || leadsToCode(link))
  );
}

/** By the same rules as the links in the text. */
function leadsToCode(link: string) {
  const path = placeOf(link)?.path;
  if (!path) return false;
  return DOMPurify.isValidAttribute("a", "href", /^[a-z]:[\\/]/i.test(path) ? `/${path}` : path);
}

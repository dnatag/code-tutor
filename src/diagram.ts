import type { Diagram } from "./api";
import { flowchartOf } from "./flowchart";
import { sequenceOf } from "./sequence";

/** Draws what Rust has read and checked. Null for any other text, because an agent may use the same name for a code
 *  block of its own. */
export function drawingOf(text: string): HTMLElement | null {
  let diagram: Partial<Record<string, unknown>> | null;
  try {
    diagram = JSON.parse(text);
  } catch {
    return null;
  }
  const has = (...lists: string[]) => lists.every((list) => Array.isArray(diagram?.[list]));
  if (has("boxes", "arrows")) return flowchartOf(diagram as Extract<Diagram, { boxes: unknown }>);
  if (has("parts", "steps")) return sequenceOf(diagram as Extract<Diagram, { steps: unknown }>);
  return null;
}

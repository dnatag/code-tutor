// Lays out a written lesson: why it is there, its steps, and the part to remember. What an agent writes in another
// way stays as it is.
import { make } from "./dom";
import { drawJourney } from "./journey";

export function layOut(lesson: HTMLElement, why: string, check: HTMLElement | null) {
  const title = lesson.querySelector("h1");
  if (title) {
    const first = title.firstChild;
    // The bar above says which lesson it is.
    if (first instanceof Text) first.data = first.data.replace(/^\s*Lesson \d+\s*[:.–—-]\s*/i, "");
    if (why) title.after(make("p", "why", `Why this lesson: ${why}`));
  }
  if (check) (title ? (lesson.querySelector(".why") ?? title) : lesson.lastElementChild)?.after(check);
  labelled(lesson, "in one sentence")?.classList.add("lead");
  const remember = labelled(lesson, "the part to remember");
  if (remember) {
    const box = make("div", "remember");
    const parts: Element[] = [remember];
    // It goes on until the next part of the lesson.
    for (let next = remember.nextElementSibling; next && !beginsPart(next); next = next.nextElementSibling) parts.push(next);
    remember.before(box);
    box.append(...parts);
  }
  drawJourney(lesson);
}

/** The bold words with a colon that a part of the lesson begins with. */
function labelOf(part: Element): string | null {
  const first = part.localName === "p" ? [...part.childNodes].find((node) => node.textContent?.trim()) : null;
  if (!(first instanceof HTMLElement) || first.localName !== "strong") return null;
  const text = first.textContent.trim();
  const colon = text.endsWith(":") || first.nextSibling?.textContent?.trimStart().startsWith(":");
  return colon ? text.replace(/:$/, "").toLowerCase() : null;
}

const labelled = (lesson: Element, label: string) => [...lesson.children].find((part) => labelOf(part) === label);

/** Also what the lesson leaves for later, which stands in italics on its own. */
const beginsPart = (part: Element) =>
  labelOf(part) !== null ||
  /^(h[1-6]|hr|ol)$/.test(part.localName) ||
  (part.localName === "p" && part.childNodes.length === 1 && part.firstElementChild?.localName === "em");

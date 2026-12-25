// Lays out a written lesson: why it is there, its steps, and the part to remember. What an agent writes in another
// way stays as it is.
import { make } from "./dom";
import { drawJourney } from "./journey";
import { language, languages, t } from "./text";

/** `Lesson 2:` in any language, because a course can be in another one than the page. */
const NUMBER = new RegExp(
  `^\\s*(?:${Object.values(languages).map(({ lessonNumber }) => lessonNumber(1).replace("1", "\\d+").replaceAll(" ", "\\s*")).join("|")})\\s*[:：.–—-]\\s*`,
  "i",
);

export function layOut(lesson: HTMLElement, why: string, check: HTMLElement | null) {
  const title = lesson.querySelector("h1");
  if (title) {
    const first = title.firstChild;
    // The bar above says which lesson it is.
    if (first instanceof Text) first.data = first.data.replace(NUMBER, "");
    if (why) {
      const reason = make("span", "", why);
      reason.lang = lesson.lang;
      const line = make("p", "why", t.whyThisLesson);
      line.lang = language;
      line.append(reason);
      title.after(line);
    }
  }
  if (check) check.lang = language;
  if (check) (title ? (lesson.querySelector(".why") ?? title) : lesson.lastElementChild)?.after(check);
  labelled(lesson, "lead")?.classList.add("lead");
  const remember = labelled(lesson, "remember");
  if (remember) {
    const box = make("div", "remember");
    const parts: Element[] = [remember];
    // It goes on until the next part of the lesson.
    for (let next = remember.nextElementSibling; next && !beginsPart(next); next = next.nextElementSibling) parts.push(next);
    remember.before(box);
    box.append(...parts);
  }
  for (const part of lesson.children) part.classList.toggle("later", isLater(part));
  drawJourney(lesson);
}

/** The bold words with a colon that a part of the lesson begins with. */
function labelOf(part: Element): string | null {
  const first = part.localName === "p" ? [...part.childNodes].find((node) => node.textContent?.trim()) : null;
  if (!(first instanceof HTMLElement) || first.localName !== "strong") return null;
  const text = first.textContent.trim();
  const colon = /[:：]$/.test(text) || /^\s*[:：]/.test(first.nextSibling?.textContent ?? "");
  return colon ? text.replace(/\s*[:：]$/, "").toLowerCase() : null;
}

function labelled(lesson: Element, part: "lead" | "remember") {
  const labels = Object.values(languages).map(({ lessonParts }) => lessonParts[part]);
  return [...lesson.children].find((one) => labels.includes(labelOf(one) ?? ""));
}

/** What the lesson leaves for later stands in italics on its own. */
const isLater = (part: Element) => part.localName === "p" && part.childNodes.length === 1 && part.firstElementChild?.localName === "em";

const beginsPart = (part: Element) =>
  labelOf(part) !== null ||
  /^(h[1-6]|hr|ol)$/.test(part.localName) ||
  isLater(part);

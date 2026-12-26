// The language of the page, and everything it says. Each language is one file in ./text.
import type { Language } from "./bindings/Language";
import type { Note } from "./bindings/Note";
import type { Problem } from "./bindings/Problem";
import { en, type Texts } from "./text/en";
import { zhHans } from "./text/zh-Hans";
import { zhHant } from "./text/zh-Hant";

export const languages: Record<Language, Texts> = { en, "zh-Hans": zhHans, "zh-Hant": zhHant };

export let language: Language = "en";
/** The texts in this language. Read it when something is shown, and not while a module loads. */
export let t: Texts = en;

/** Changes the language of the page, also of what `index.html` holds. */
export function speak(chosen: Language) {
  language = chosen;
  t = languages[chosen];
  document.documentElement.lang = chosen;
  for (const node of document.querySelectorAll<HTMLElement>("[data-t]")) node.textContent = textFor(node.dataset.t!);
  for (const [key, attribute] of [["tTitle", "title"], ["tLabel", "aria-label"], ["tPlaceholder", "placeholder"]] as const) {
    const name = key.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
    for (const node of document.querySelectorAll<HTMLElement>(`[data-${name}]`)) node.setAttribute(attribute, textFor(node.dataset[key]!));
  }
}

function textFor(key: string): string {
  const text = t[key as keyof Texts];
  if (typeof text !== "string") throw new Error(`index.html asks for “${key}”, which isn't a text`);
  return text;
}

/** Says what went wrong. Rust sends a `Problem`, which gets no period, and anything else already is text. */
export function explain(error: unknown): string {
  if (error instanceof Error) return error.message;
  const problem = error as Partial<Problem> | null;
  const say = problem?.type && (t.problems[problem.type] as ((about: unknown) => string) | undefined);
  // The reason may come from the system, with a period of its own.
  return say ? say("about" in problem ? problem.about : undefined).replace(/[.。]\s*$/, "") : String(error);
}

/** What the app itself says in a conversation, as Markdown. */
export function noteText(note: Note, text = ""): string {
  switch (note.type) {
    case "summary":
    case "lineByLine":
    case "diagram":
      return t.asked[note.type];
    case "labTopics":
      return t.labTopics;
    case "lab":
      return t.forTheLab(text, note.about);
    case "stopped":
    case "listOnly":
    case "unanswered":
      return t[note.type];
    default:
      return t[note.type](explain(note.about));
  }
}

/** A list of every language by its own name, to choose from. */
export function fillLanguages(menu: HTMLSelectElement) {
  menu.replaceChildren(
    ...(Object.keys(languages) as Language[]).map((one) => {
      const option = new Option(languages[one].ownName, one, one === language, one === language);
      option.lang = one;
      return option;
    }),
  );
}

// Finds the lines of an earlier question again, because agents keep changing the files.
import type { Lines } from "./api";

const NEARBY = 3;
/** Lines such as `}` are everywhere, so they say nothing about the place. */
const hasWords = (line: string) => /[\p{L}\p{N}]/u.test(line);

/** The nearest lines with words, from a row (counted from 0) up or down. The closest one comes first. */
function nearest(lines: string[], from: number, step: 1 | -1) {
  const found: string[] = [];
  for (let at = from; at >= 0 && at < lines.length && found.length < NEARBY; at += step) {
    if (hasWords(lines[at]!)) found.push(lines[at]!);
  }
  return found;
}
const around = (lines: string[], start: number, end: number) => ({
  before: nearest(lines, start - 2, -1),
  after: nearest(lines, end, 1),
});

/** How many lines are the same and in the same order. Others may have come between them. */
function same(then: string[], now: string[]): number {
  if (!then.length || !now.length) return 0;
  if (then[0] === now[0]) return 1 + same(then.slice(1), now.slice(1));
  return Math.max(same(then.slice(1), now), same(then, now.slice(1)));
}

type Surroundings = Pick<Lines, "before" | "after">;

/** Every place with the same text, and how much the lines around it are like the ones that were there. */
function placesOf(lines: string[], quoted: string[], { before, after }: Surroundings) {
  const known = before.length + after.length;
  // One side may have changed entirely, but one line alone can be a coincidence.
  const enough = Math.max(known / 2, Math.min(2, known));
  return lines.flatMap((_, at) => {
    if (!quoted.every((line, index) => lines[at + index] === line)) return [];
    const now = around(lines, at + 1, at + quoted.length);
    const score = same(before, now.before) + same(after, now.after);
    return [{ start: at + 1, alike: known > 0 && score >= enough, exact: score === known }];
  });
}

/** What to keep with a question, so that its lines, counted from 1, can be found again. */
export function surroundings(lines: string[], start: number, end: number): Pick<Lines, "before" | "after" | "twin"> {
  const beside = around(lines, start, end);
  const places = placesOf(lines, lines.slice(start - 1, end), beside);
  return { ...beside, twin: places.filter(({ alike }) => alike).length > 1 };
}

/** The first row of the lines now, or null when that isn't certain. */
export function findAgain(lines: string[], { start, quote, before, after, twin }: Lines): number | null {
  const quoted = quote.split("\n");
  const places = placesOf(lines, quoted, { before, after });
  const old = places.find((place) => place.start === start);
  // Nothing around it has changed. Also when nothing is known, because the app didn't keep those lines at first.
  if (old?.exact) return start;
  // With a twin, any other place could be the twin's, and the lines themselves may be gone.
  if (twin) return null;
  // Nothing is known about the lines around it, so only a longer text that is there once will do.
  if (!before.length && !after.length) {
    return places.length === 1 && quoted.filter(hasWords).length >= NEARBY ? places[0]!.start : null;
  }
  const likely = places.filter(({ alike }) => alike);
  return likely.length === 1 ? likely[0]!.start : null;
}

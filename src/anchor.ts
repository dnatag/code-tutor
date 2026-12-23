// Finds the lines of an earlier question again, because agents keep changing the files.
import type { Lines } from "./api";

const NEARBY = 3;
/** Lines such as `}` are everywhere, so they say nothing about the place. */
const hasWords = (line: string) => /[\p{L}\p{N}]/u.test(line);

const nearest = (lines: string[]) => lines.filter(hasWords).slice(0, NEARBY);

/** The nearest lines with words around some rows, counted from 1. The closest one comes first. */
export function around(lines: string[], start: number, end: number): Pick<Lines, "before" | "after"> {
  return { before: nearest(lines.slice(0, start - 1).reverse()), after: nearest(lines.slice(end)) };
}

/** How many lines are the same and in the same order. Others may have come between them. */
function same(then: string[], now: string[]): number {
  if (!then.length || !now.length) return 0;
  if (then[0] === now[0]) return 1 + same(then.slice(1), now.slice(1));
  return Math.max(same(then.slice(1), now), same(then, now.slice(1)));
}

/** The first row of the lines now, or null when that isn't certain. */
export function findAgain(lines: string[], { start, quote, before, after }: Lines): number | null {
  const quoted = quote.split("\n");
  const places = lines.flatMap((_, at) => (quoted.every((line, index) => lines[at + index] === line) ? [at + 1] : []));
  const known = before.length + after.length;
  // Asked before the app kept the lines around, or about the whole file.
  if (!known && places.includes(start)) return start;
  // Nothing else in the file looks like it.
  if (places.length === 1 && (places[0] === start || quoted.filter(hasWords).length >= NEARBY)) return places[0]!;

  const scored = places.map((place) => {
    const now = around(lines, place, place + quoted.length - 1);
    return { place, score: same(before, now.before) + same(after, now.after) };
  });
  const best = Math.max(...scored.map(({ score }) => score));
  // One side may have changed entirely, but one line alone can be a coincidence.
  if (!known || best < Math.max(known / 2, Math.min(2, known))) return null;
  const likely = scored.filter(({ score }) => score === best).map(({ place }) => place);
  if (likely.length === 1) return likely[0]!;
  // Copies with the same lines around them. Where nothing has changed, it is the one that was asked about.
  return best === known && likely.includes(start) ? start : null;
}

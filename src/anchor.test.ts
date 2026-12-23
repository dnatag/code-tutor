import { expect, test } from "vitest";
import { around, findAgain } from "./anchor";

const code = `fn next(&mut self) -> Option<Lesson> {
    if self.closing {
        return None;
    }
    let lesson = self.reading()?;
    if lesson.is_done() {
        return None;
    }
    Some(lesson)
}`.split("\n");

const asked = (start: number, end = start, lines = code) => ({
  path: "a.rs",
  start,
  end,
  quote: lines.slice(start - 1, end).join("\n"),
  diff: false,
  ...around(lines, start, end),
});
const insert = (at: number, ...added: string[]) => [...code.slice(0, at), ...added, ...code.slice(at)];

test("stays where it was in a file that hasn't changed", () => {
  code.forEach((_, index) => expect(findAgain(code, asked(index + 1))).toBe(index + 1));
  const copies = Array.from({ length: 12 }, () => "same();");
  expect(findAgain(copies, asked(6, 6, copies))).toBe(6);
});

test("follows its lines, also when the same text is now in the old place", () => {
  const four = insert(0, "// One", "// Two", "// Three", "// Four");
  expect(four[6]).toBe(code[6]); // The other `return None;` is where the question was asked.
  expect(findAgain(four, asked(7))).toBe(11);
  expect(findAgain(four, asked(3))).toBe(7);
  expect(findAgain(code, asked(11, 11, four))).toBe(7);
});

test("survives a change right beside it", () => {
  expect(findAgain(insert(6, "        // They are through."), asked(7))).toBe(8);
});

test("finds a whole function that moved, and one asked about before the app kept the lines around", () => {
  const moved = ["struct A;", ...code, "struct B;"];
  expect(findAgain(moved, asked(1, 10))).toBe(2);
  expect(findAgain(moved, { ...asked(5, 9), before: [], after: [] })).toBe(6);
  expect(findAgain(code, { ...asked(7), before: [], after: [] })).toBe(7);
});

test("doesn't guess", () => {
  const without = [...code.slice(0, 5), ...code.slice(8)];
  expect(findAgain(without, asked(7))).toBeNull(); // Only the other one is left.
  expect(findAgain(insert(0, "// One"), { ...asked(7), before: [], after: [] })).toBeNull();
  expect(findAgain(code.with(6, "        return self.first();"), asked(7))).toBeNull();
  expect(findAgain([], asked(7))).toBeNull();
});

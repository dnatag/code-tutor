import { expect, test } from "vitest";
import { findAgain, surroundings } from "./anchor";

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
  ...surroundings(lines, start, end),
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

test("never moves to a similar function while its own lines may still be there", () => {
  const load = (name: string) => [
    `fn ${name}(a: &str) -> Option<User> {`,
    "    let a = a.trim();",
    "    let b = clean(a);",
    "    let found = find(b);",
    "    if found.is_empty() {",
    "        return None;",
    "    }",
    "    let user = parse(found);",
    "    log(user);",
    "    Some(user)",
    "}",
  ];
  const two = [...load("first"), "", ...load("second")];
  expect(findAgain(two, asked(6, 6, two))).toBe(6);
  expect(findAgain(two, asked(18, 18, two))).toBe(18);
  const edited = (row: number, text: string) => findAgain(two.with(row - 1, text), asked(6, 6, two));
  expect(edited(4, "    let found = search(b);")).toBeNull();
  expect(edited(6, "        return cached(a);")).toBeNull();
});

test("doesn't take the only copy that is left for the one that was asked about", () => {
  const load = (name: string, end: string) => [
    `fn ${name}(id: u32) -> Option<User> {`,
    "    let raw = db.get(id)?;",
    "    if raw.is_empty() {",
    "        return None;",
    "    }",
    `    ${end}`,
    "}",
    "",
  ];
  const two = [...load("load_user", "Some(parse(raw))"), ...load("load_admin", "check(raw).ok()")];
  const edited = two.with(1, "    let raw = cache.get(id)?;");
  expect(findAgain(edited, asked(2, 4, two))).toBeNull();
  expect(findAgain(two.slice(8), asked(4, 4, two))).toBeNull(); // The other one is now in the old place.
});

test("is quick in a long file", () => {
  const long = Array.from({ length: 20_000 }, (_, index) => (index % 4 ? "}" : `call(${index});`));
  const started = performance.now();
  expect(findAgain(["// One", ...long], asked(15_001, 15_001, long))).toBe(15_002);
  expect(findAgain(long, asked(15_003, 15_003, long))).toBe(15_003);
  expect(performance.now() - started).toBeLessThan(500);
});

test("doesn't guess", () => {
  const without = [...code.slice(0, 5), ...code.slice(8)];
  expect(findAgain(without, asked(7))).toBeNull(); // Only the other one is left.
  expect(findAgain(insert(0, "// One"), { ...asked(7), before: [], after: [] })).toBeNull();
  expect(findAgain(code.with(6, "        return self.first();"), asked(7))).toBeNull();
  expect(findAgain([], asked(7))).toBeNull();
});

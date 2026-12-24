// @vitest-environment jsdom
import { expect, test } from "vitest";
import page from "../index.html?raw";

document.body.innerHTML = page;
const { exactRowOf, nameAt, rangeName, rowOf, runsOf } = await import("./code");

const line = (old: number | null, now: number | null) => ({ old, new: now });
// Line 2 was replaced by two lines, and line 4 was removed.
const changed = [line(1, 1), line(2, null), line(null, 2), line(null, 3), line(3, 4), line(4, null)];
const removed = [line(1, null), line(2, null)];

test("finds the row with a line of the new version", () => {
  expect(rowOf(2, changed)).toBe(3);
  expect(rowOf(4, changed)).toBe(5);
  expect(rowOf(99, changed)).toBe(5); // The last line that is still there.
  expect(rowOf(2, removed)).toBe(2);
  expect(rowOf(7, null)).toBe(7);
});

test("names lines as the learner's editor does", () => {
  expect(rangeName(3, 4, changed)).toBe("Lines 2–3");
  expect(rangeName(2, 2, changed)).toBe("Line 2 of the old version");
  expect(rangeName(1, 3, changed)).toBe("Lines 1–2 and old line 2");
  expect(rangeName(5, 6, null)).toBe("Lines 5–6");
});

test("finds every run of changed lines", () => {
  expect(runsOf(changed)).toEqual([2, 6]);
  expect(runsOf([line(null, 1), line(null, 2)])).toEqual([]); // A new file has no old lines to compare with.
  expect(runsOf(null)).toEqual([]);
});

test("finds the name at a position", () => {
  const text = "  let größe = $add(self.a1, 12);";
  expect(["größe", "größe", "$add", "self", "a1", null].map((_, index) => nameAt(text, [6, 11, 15, 19, 26, 29][index]!))).toEqual([
    "größe", "größe", "$add", "self", "a1", null,
  ]);
  expect(nameAt("", 0)).toBeNull();
});

test("a change has no row for a line that it doesn't have", () => {
  const numbers = [{ old: 1, new: 1 }, { old: 2, new: null }, { old: null, new: 2 }];
  expect([2, 9, 0].map((line) => exactRowOf(line, numbers))).toEqual([3, 0, 0]);
  expect(rowOf(9, numbers)).toBe(3);
});

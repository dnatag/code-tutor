import { expect, test } from "vitest";
import type { FileInChange } from "./api";
import { ago, sizeOf, summaryOf } from "./change";

test("says how long ago something was", () => {
  expect(ago(1000, 1030)).toBe("just now");
  expect(ago(1000, 1000 + 5 * 60)).toBe("5 minutes ago");
  expect(ago(1000, 1000 + 3 * 86_400)).toBe("3 days ago");
  expect(ago(2000, 1000)).toBe("just now"); // A clock that is wrong.
});

test("says how much changed", () => {
  expect(sizeOf({ commits: 1, uncommitted_files: 0 })).toBe("1 commit");
  expect(sizeOf({ commits: 3, uncommitted_files: 2 })).toBe("3 commits and 2 uncommitted files");
});

test("counts only the files that are worth reading", () => {
  const file = (path: string, in_lesson: boolean, set_aside: FileInChange["set_aside"] = null): FileInChange => ({
    path,
    moved_from: null,
    change: "changed",
    added_lines: 1,
    removed_lines: 0,
    set_aside,
    in_lesson,
  });
  const files = [file("a", true), file("b", false), file("Cargo.lock", false, "lock file")];
  expect(summaryOf({ base: "main", name: "sums", files })).toBe("sums since main · 1 of 2 files in the lesson");
});

import { expect, test } from "vitest";
import { placeOf } from "./links";

test("reads the ways to point at lines", () => {
  expect(placeOf("/x/a.rs:12")).toEqual({ path: "/x/a.rs", line: 12, end: 12 });
  expect(placeOf("/x/a.rs:12-20")).toEqual({ path: "/x/a.rs", line: 12, end: 20 });
  expect(placeOf("/x/a.rs#L3-L5")).toEqual({ path: "/x/a.rs", line: 3, end: 5 });
  expect(placeOf("/x/my%20file.rs")).toEqual({ path: "/x/my file.rs", line: 1, end: 1 });
  expect(placeOf("src/a.rs:7")).toEqual({ path: "src/a.rs", line: 7, end: 7 });
  expect(placeOf("main.rs:7")).toEqual({ path: "main.rs", line: 7, end: 7 });
});

test("leaves other links alone", () => {
  for (const other of ["https://a.b/c", "javascript:alert(1)", "//a.b/c", "#top"]) expect(placeOf(other)).toBeNull();
});

// @vitest-environment jsdom
import { expect, test } from "vitest";
import page from "../index.html?raw";

document.body.innerHTML = page;
const { shapeOf, spread } = await import("./minimap");

test("the shape of a file keeps its indents and leaves out empty lines", () => {
  expect(shapeOf(["fn a() {", "\tb", "", "}"], null)[" "]).toBe("M0 0.5H8M4 1.5H5M0 3.5H1");
  expect(shapeOf(["a", "b"], ["-", "+"])).toEqual({ "+": "M0 1.5H1", "-": "M0 0.5H1", " ": "" });
});

test("marks that would cover each other move apart", () => {
  expect(spread([10, 100], 20, 200)).toEqual([10, 100]);
  expect(spread([10, 12, 13], 20, 200)).toEqual([10, 30, 50]);
  expect(spread([190, 195], 20, 200)).toEqual([160, 180]); // At the end of the file.
  expect(spread([-8], 20, 200)).toEqual([0]);
  expect(spread([0, 0, 0, 0], 20, 40)).toEqual([0, 10, 20, 30]); // No room for all of them.
});

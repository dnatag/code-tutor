// @vitest-environment jsdom
import { expect, test } from "vitest";
import { highlight, languageOf } from "./highlight";

test("knows a language by its extension", () => {
  expect(languageOf("src/a.rs")).toBe("rust");
  expect(languageOf("a.go")).toBe("go");
  expect(languageOf("LICENSE")).toBeNull();
  expect(languageOf("a.constructor")).toBeNull();
});

test("colours code without changing it", async () => {
  const lines = ['fn main() {', '    println!("<b>");', "", "}"];
  const pieces = (await highlight("a.rs", lines))!;
  expect(pieces.map((line) => line.map((piece) => piece.textContent).join(""))).toEqual(lines);
  expect(pieces[0]![0]!.style.getPropertyValue("--shiki-dark")).toMatch(/^#/);
});

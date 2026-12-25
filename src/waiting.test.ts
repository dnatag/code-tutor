// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Answering } from "./bindings/Answering";
import { placeOf } from "./links";
import { speak } from "./text";
import { answeredBy, WaitingRow } from "./waiting";

const live = (news: Partial<Answering>): Answering => ({ text: "", doing: "Thinking", reading: null, seconds: 0, ...news });
const said = ({ node }: WaitingRow) => node.querySelector("span")!.textContent;

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  speak("en");
  vi.useRealTimers();
});

test("says who starts, and which file is read, in every language", () => {
  answeredBy({ agent: "claude", agents: [{ value: "claude", name: "Claude Code" }] });
  const row = new WaitingRow(0, () => {});
  row.show(live({ doing: "Starting" }));
  expect(said(row)).toBe("Starting Claude Code");
  const reading = { path: "src/50% off/lib.rs", line: 12 };
  row.show(live({ doing: "Reading the code", reading }));
  expect(said(row)).toBe("Reading lib.rs");
  const link = row.node.querySelector("a")!;
  expect(placeOf(link.getAttribute("href")!)).toEqual({ ...reading, end: 12 });
  row.show(live({ doing: "Reading the code", reading: { ...reading } }));
  expect(row.node.querySelector("a")).toBe(link); // The same one, so that a click isn't lost.
  speak("zh-Hant");
  row.show(live({ doing: "Reading the code", reading: { ...reading, line: 13 } }));
  expect(said(row)).toBe("正在讀 lib.rs");
  row.end();
});

test("shows the time only while a long wait has brought no text", () => {
  const row = new WaitingRow(8, () => {});
  const clock = row.node.querySelector("small")!;
  row.show(live({ seconds: 8 }));
  expect(clock.hidden).toBe(true);
  vi.advanceTimersByTime(3000);
  expect([clock.hidden, clock.textContent]).toEqual([false, "11 s"]);
  row.show(live({ doing: "Writing", text: "It" }));
  expect(clock.hidden).toBe(true);
  vi.advanceTimersByTime(20_000);
  row.show(live({ seconds: 0 })); // The next answer.
  expect(clock.hidden).toBe(true);
  row.end();
});

// Describes a change in words, and lists its files.
import type { ChangeInfo, FileInChange, FoundChange } from "./api";
import { $, make } from "./dom";

const count = (number: number, one: string, many = `${one}s`) => `${number} ${number === 1 ? one : many}`;

/** How long ago, from seconds since 1970. */
export function ago(at: number, now = Date.now() / 1000): string {
  const units: [Intl.RelativeTimeFormatUnit, number][] = [["day", 86_400], ["hour", 3600], ["minute", 60]];
  const passed = Math.max(0, now - at);
  const [unit, size] = units.find(([, size]) => passed >= size) ?? ["minute", 60];
  if (passed < 60) return "just now";
  return new Intl.RelativeTimeFormat("en", { numeric: "auto" }).format(-Math.floor(passed / size), unit);
}

/** What a change contains, such as `3 commits and 2 uncommitted files`. */
export function sizeOf({ commits, uncommitted_files }: Pick<FoundChange, "commits" | "uncommitted_files">): string {
  const parts = [];
  if (commits) parts.push(count(commits, "commit"));
  if (uncommitted_files) parts.push(count(uncommitted_files, "uncommitted file"));
  return parts.join(" and ");
}

const signs = { added: "New", changed: "Changed", removed: "Removed" };

function fileRow(file: FileInChange) {
  const row = make("li");
  const link = make("a", file.change);
  link.setAttribute("href", `${encodeURIComponent(file.path)}:1`);
  link.append(make("span", "", file.path));
  const size = file.set_aside ?? `+${file.added_lines} −${file.removed_lines}`;
  link.append(make("small", "", `${file.moved_from ? "Moved" : signs[file.change]} · ${size}`));
  row.append(link);
  return row;
}

/** The others are there too, but folded. */
const SHOWN = 60;

function group(title: string, rows: HTMLElement[]) {
  if (!rows.length) return [];
  const items = make("ul", "files");
  items.append(...rows.slice(0, SHOWN));
  if (rows.length > SHOWN) {
    const [more, others, rest] = [make("li"), make("details"), make("ul")];
    rest.append(...rows.slice(SHOWN));
    others.append(make("summary", "", `${rows.length - SHOWN} more`), rest);
    more.append(others);
    items.append(more);
  }
  return [make("h2", "", `${title} (${rows.length})`), items];
}

/** One line about the change, for the bar above the lesson. */
export function summaryOf({ base, name, files }: Pick<ChangeInfo, "base" | "name" | "files">): string {
  const worth = files.filter((file) => !file.set_aside);
  const covered = worth.filter((file) => file.in_lesson).length;
  const from = base ? `${name} since ${base}` : `${name}, uncommitted`;
  return `${from} · ${covered} of ${count(worth.length, "file")} in the lesson`;
}

/** Lists every file, so that the learner sees what the lesson leaves out. */
export function drawFiles(change: ChangeInfo) {
  $("where").textContent = summaryOf(change);
  $("contents-title").textContent = "What changed";
  const copied = `${sizeOf(change)}. Copied ${ago(change.taken_at)}.`;
  $("progress").textContent = change.unsettled
    ? `${copied} Files were still changing at that moment, so this may be half-finished work.`
    : copied;
  const worth = change.files.filter((file) => !file.set_aside);
  const rows = (files: FileInChange[]) => files.map(fileRow);
  const leftOut = change.left_out.map(({ path, reason }) => {
    const row = make("li");
    row.append(make("span", "", path), make("small", "", reason));
    return row;
  });
  $("files").replaceChildren(
    ...group("Not in the lesson", rows(worth.filter((file) => !file.in_lesson))),
    ...group("In the lesson", rows(worth.filter((file) => file.in_lesson))),
    ...group("Set aside", rows(change.files.filter((file) => file.set_aside))),
    ...group("Left out of the copy", leftOut),
  );
}

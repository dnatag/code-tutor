// Describes a change in words, and lists its files.
import type { ChangeInfo, FileInChange, FoundChange } from "./api";
import { $, make } from "./dom";
import { language, t } from "./text";

/** How long ago, from seconds since 1970. */
export function ago(at: number, now = Date.now() / 1000): string {
  const units: [Intl.RelativeTimeFormatUnit, number][] = [["day", 86_400], ["hour", 3600], ["minute", 60]];
  const passed = Math.max(0, now - at);
  const [unit, size] = units.find(([, size]) => passed >= size) ?? ["minute", 60];
  if (passed < 60) return t.justNow;
  return new Intl.RelativeTimeFormat(language, { numeric: "auto" }).format(-Math.floor(passed / size), unit);
}

/** What a change contains, such as `3 commits and 2 uncommitted files`. */
export const sizeOf = ({ commits, uncommitted_files }: Pick<FoundChange, "commits" | "uncommitted_files">) =>
  t.size(commits, uncommitted_files);

function fileRow(file: FileInChange) {
  const row = make("li");
  const link = make("a", file.change);
  link.setAttribute("href", `${encodeURIComponent(file.path)}:1`);
  link.append(make("span", "", file.path));
  const size = file.set_aside ? t.reason(file.set_aside) : `+${file.added_lines} −${file.removed_lines}`;
  link.append(make("small", "", `${t.fileChanges[file.moved_from ? "moved" : file.change]} · ${size}`));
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
    others.append(make("summary", "", t.more(rows.length - SHOWN)), rest);
    more.append(others);
    items.append(more);
  }
  return [make("h2", "", t.group(title, rows.length)), items];
}

/** One line about the change, for the bar above the lesson. */
export function summaryOf({ base, name, files }: Pick<ChangeInfo, "base" | "name" | "files">): string {
  const worth = files.filter((file) => !file.set_aside);
  const covered = worth.filter((file) => file.in_lesson).length;
  const from = base ? t.changeSince(name, base) : t.changeUncommitted(name);
  return `${from} · ${t.filesInLesson(covered, worth.length)}`;
}

/** Lists every file, so that the learner sees what the lesson leaves out. */
export function drawFiles(change: ChangeInfo) {
  $("where").textContent = summaryOf(change);
  const copied = t.copied(sizeOf(change), ago(change.taken_at));
  $("copied").textContent = change.unsettled
    ? `${copied} ${t.unsettled}`
    : copied;
  const worth = change.files.filter((file) => !file.set_aside);
  const rows = (files: FileInChange[]) => files.map(fileRow);
  const leftOut = change.left_out.map(({ path, reason }) => {
    const row = make("li");
    row.append(make("span", "", path), make("small", "", t.reason(reason)));
    return row;
  });
  $("files").replaceChildren(
    ...group(t.notInLesson, rows(worth.filter((file) => !file.in_lesson))),
    ...group(t.inLesson, rows(worth.filter((file) => file.in_lesson))),
    ...group(t.setAside, rows(change.files.filter((file) => file.set_aside))),
    ...group(t.leftOut, leftOut),
  );
}

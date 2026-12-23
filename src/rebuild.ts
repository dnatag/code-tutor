// Writes the open lesson, or the whole course, again.
import { api, type ChangeInfo } from "./api";
import { openLesson, openLessonName } from "./course";
import { $, report } from "./dom";

const dialog = $<HTMLDialogElement>("rebuilding");

export function connectRebuild(change: ChangeInfo | null) {
  const lesson = $<HTMLButtonElement>("rebuild-lesson");
  const course = $<HTMLButtonElement>("rebuild-course");
  const [title, note] = lesson.children as unknown as [HTMLElement, HTMLElement];

  $("rebuild").onclick = () => {
    title.textContent = change ? "This lesson, from the newest version" : openLessonName();
    note.textContent = change
      ? "If the work has moved on, that becomes a new lesson, and this one stays under What changed."
      : "Removes its chat and the questions you asked about the code in it.";
    dialog.showModal();
  };
  $("keep").onclick = () => dialog.close();

  const rebuild = async (begin: () => Promise<void>) => {
    lesson.disabled = course.disabled = true;
    try {
      await begin();
      location.reload(); // Like another project: with a clean page.
    } catch (error) {
      dialog.close(); // The message would be hidden behind it.
      report(error);
    }
    lesson.disabled = course.disabled = false;
  };
  lesson.onclick = () =>
    rebuild(async () => {
      if (change && !(await api.changeIsCurrent())) await api.teachChange(change.source, change.base);
      else await api.rebuildLesson(openLesson()!);
    });
  course.onclick = () => rebuild(api.rebuildCourse);
}

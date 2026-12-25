// Writes the open lesson, or the whole course, again.
import { api, type ChangeInfo } from "./api";
import { openLesson, openLessonName } from "./course";
import { $, report } from "./dom";
import { t } from "./text";

const dialog = $<HTMLDialogElement>("rebuilding");

export function connectRebuild(change: ChangeInfo | null) {
  const lesson = $<HTMLButtonElement>("rebuild-lesson");
  const course = $<HTMLButtonElement>("rebuild-course");
  const [title, note] = lesson.children as unknown as [HTMLElement, HTMLElement];

  $("rebuild").onclick = () => {
    title.textContent = change ? t.thisLessonNewest : openLessonName();
    note.textContent = change
      ? t.thisLessonNewestNote
      : t.lessonAgainNote;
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

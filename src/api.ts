// The commands in src-tauri/src/commands.rs. `cargo test` generates the types in ./bindings.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Aim } from "./bindings/Aim";
import type { Angle } from "./bindings/Angle";
import type { Language } from "./bindings/Language";
import type { Idea } from "./bindings/Idea";
import type { Offer } from "./bindings/Offer";
import type { Refusal } from "./bindings/Refusal";
import type { ChangeInfo } from "./bindings/ChangeInfo";
import type { ChangeLesson } from "./bindings/ChangeLesson";
import type { ChangeList } from "./bindings/ChangeList";
import type { Course } from "./bindings/Course";
import type { Conversation } from "./bindings/Conversation";
import type { Definition } from "./bindings/Definition";
import type { Diagram } from "./bindings/Diagram";
import type { Flowchart } from "./bindings/Flowchart";
import type { Event } from "./bindings/Event";
import type { FactCheck } from "./bindings/FactCheck";
import type { Familiarity } from "./bindings/Familiarity";
import type { Level } from "./bindings/Level";
import type { Profile } from "./bindings/Profile";
import type { Skill } from "./bindings/Skill";
import type { Technology } from "./bindings/Technology";
import type { FileInChange } from "./bindings/FileInChange";
import type { FoundChange } from "./bindings/FoundChange";
import type { Lesson } from "./bindings/Lesson";
import type { Lines } from "./bindings/Lines";
import type { AgentOptions } from "./bindings/AgentOptions";
import type { Numbers } from "./bindings/Numbers";
import type { Overview } from "./bindings/Overview";
import type { Progress } from "./bindings/Progress";
import type { Question } from "./bindings/Question";
import type { Since } from "./bindings/Since";
import type { Source } from "./bindings/Source";
import type { Sequence } from "./bindings/Sequence";
import type { SourceFile } from "./bindings/SourceFile";
import type { Thread } from "./bindings/Thread";

export type { Choice } from "./bindings/Choice";
export type { Language, Aim, Angle, Idea, Offer, Refusal, Familiarity, Level, Profile, Skill, Technology };
export type { AgentOptions, ChangeInfo, ChangeLesson, Diagram, FactCheck, FileInChange, Flowchart, FoundChange, Numbers, Sequence, Since, Source };
export type { Conversation, Course, Definition, Lesson, Lines, Overview, Progress, Question, SourceFile, Thread };

export const api = {
  /** The language of the app. */
  language: () => invoke<Language>("language"),
  /** Changes it, also for new courses. */
  useLanguage: (language: Language) => invoke<void>("use_language", { language }),
  /** The open project, or null when there is none. */
  overview: () => invoke<Overview | null>("overview"),
  /** Every course on this computer, last used first. */
  courses: () => invoke<Course[]>("courses"),
  /** Takes a course off the list. It can come back until a project is opened or the app closes. */
  removeCourse: (root: string) => invoke<void>("remove_course", { root }),
  bringCourseBack: (root: string) => invoke<void>("bring_course_back", { root }),
  /** Continues a course whose project is now in the folder `to`, and opens it. */
  moveCourse: (from: string, to: string) => invoke<void>("move_course", { from, to }),
  closeProject: () => invoke<void>("close_project"),
  profile: () => invoke<Profile>("profile"),
  openProject: (path: string) => invoke<void>("open_project", { path }),
  files: () => invoke<string[]>("files"),
  /** Where a name in the file `from` is defined, the likeliest place first. */
  definitions: (name: string, from: string) => invoke<Definition[]>("definitions", { name, from }),
  readFile: (path: string) => invoke<SourceFile>("read_file", { path }),
  conversation: (talk: string) => invoke<Conversation>("conversation", { talk }),
  /** The ids of the lessons whose code has changed. */
  outdatedLessons: () => invoke<string[]>("outdated_lessons"),
  startCourse: () => invoke<void>("start_course"),
  planCourse: () => invoke<void>("plan_course"),
  /** Opens a lesson, and starts it if it isn't written yet. */
  openLesson: (lesson: string) => invoke<void>("open_lesson", { lesson }),
  /** Finishes a lesson and opens the one after it. Gives that one's id, or null after the last lesson. */
  finishLesson: (lesson: string) => invoke<string | null>("finish_lesson", { lesson }),
  /** Checks the facts in a lesson. The conversation says how far that is. */
  checkLesson: (lesson: string) => invoke<void>("check_lesson", { lesson }),
  /** Writes a lesson again. Its conversation goes, unless that fails. The questions about the code stay. */
  rebuildLesson: (lesson: string) => invoke<void>("rebuild_lesson", { lesson }),
  /** Adds a lesson that was offered or skipped, at the end of the course. */
  addLesson: (lesson: string) => invoke<void>("add_lesson", { lesson }),
  /** Takes a lesson off the course, because they don't want it or know it already. */
  refuseLesson: (lesson: string, refusal: Refusal) => invoke<void>("refuse_lesson", { lesson, refusal }),
  moveLesson: (lesson: string, up: boolean) => invoke<void>("move_lesson", { lesson, up }),
  /** Asks for lessons about something, or for more of any kind when `wish` is empty. */
  findLessons: (wish: string) => invoke<void>("find_lessons", { wish }),
  /** Writes the next lesson, after the list was changed. */
  chooseLessons: (open: boolean) => invoke<void>("choose_lessons", { open }),
  rebuildCourse: () => invoke<void>("rebuild_course"),
  say: (talk: string, text: string) => invoke<void>("say", { talk, text }),
  /** Asks for experiments to choose from, in the chat of a lesson. */
  labTopics: (talk: string) => invoke<void>("lab_topics", { talk }),
  /** Does one of them, or one of the learner's own. The guess can be empty. */
  lab: (talk: string, topic: string, guess: string) => invoke<void>("lab", { talk, topic, guess }),
  explain: (lines: Lines, question: Question, lesson: string | null) =>
    invoke<Thread>("explain", { lines, question, lesson }),
  stop: (talk: string) => invoke<void>("stop", { talk }),
  remove: (talk: string) => invoke<void>("remove", { talk }),
  agentOptions: (agent: string) => invoke<AgentOptions>("agent_options", { agent }),
  chooseAgent: (agent: string, model: string | null, thinking: string | null) =>
    invoke<void>("choose_agent", { agent, model, thinking }),
  useProfile: (profile: Profile) => invoke<Profile>("use_profile", { profile }),
  /** What the learner wants from the open project. */
  useAim: (aim: Aim) => invoke<void>("use_aim", { aim }),
  /** What the open project is built with. */
  stack: () => invoke<Technology[]>("stack"),
  /** Unfinished work in the project's repository, and the lessons about it. */
  changes: () => invoke<ChangeList>("changes"),
  /** Copies a change and opens it in place of the project. Without a base, the app finds where the work began. */
  teachChange: (source: Source, base: string | null) => invoke<void>("teach_change", { source, base }),
  openChange: (id: string) => invoke<void>("open_change", { id }),
  deleteChange: (id: string) => invoke<void>("delete_change", { id }),
  /** Whether the original of the open change is still as it was when it was copied. */
  changeIsCurrent: () => invoke<boolean>("change_is_current"),
  onEvent: (handler: (event: Event) => void) => listen<Event>("tutor", ({ payload }) => handler(payload)),
};

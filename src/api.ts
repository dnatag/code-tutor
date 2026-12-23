// The commands in src-tauri/src/commands.rs. `cargo test` generates the types in ./bindings.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Conversation } from "./bindings/Conversation";
import type { Event } from "./bindings/Event";
import type { Lesson } from "./bindings/Lesson";
import type { Lines } from "./bindings/Lines";
import type { Models } from "./bindings/Models";
import type { Overview } from "./bindings/Overview";
import type { Progress } from "./bindings/Progress";
import type { RecentProject } from "./bindings/RecentProject";
import type { SourceFile } from "./bindings/SourceFile";
import type { Thread } from "./bindings/Thread";

export type { Choice } from "./bindings/Choice";
export type { Conversation, Lesson, Overview, Progress, RecentProject, SourceFile, Thread };

export const api = {
  /** The open project, or null when there is none. */
  overview: () => invoke<Overview | null>("overview"),
  recentProjects: () => invoke<RecentProject[]>("recent_projects"),
  openProject: (path: string) => invoke<void>("open_project", { path }),
  files: () => invoke<string[]>("files"),
  readFile: (path: string) => invoke<SourceFile>("read_file", { path }),
  conversation: (talk: string) => invoke<Conversation>("conversation", { talk }),
  startCourse: () => invoke<void>("start_course"),
  planCourse: () => invoke<void>("plan_course"),
  /** Opens a lesson, and starts it if it isn't written yet. */
  openLesson: (lesson: string) => invoke<void>("open_lesson", { lesson }),
  /** Finishes a lesson and opens the one after it. Gives that one's id, or null after the last lesson. */
  finishLesson: (lesson: string) => invoke<string | null>("finish_lesson", { lesson }),
  say: (talk: string, text: string) => invoke<void>("say", { talk, text }),
  explain: (lines: Lines, question: string, lesson: string | null) =>
    invoke<Thread>("explain", { lines, question, lesson }),
  stop: (talk: string) => invoke<void>("stop", { talk }),
  remove: (talk: string) => invoke<void>("remove", { talk }),
  models: () => invoke<Models>("models"),
  useModel: (model: string) => invoke<void>("use_model", { model }),
  useAgent: (agent: string) => invoke<void>("use_agent", { agent }),
  useBackground: (text: string) => invoke<string>("use_background", { text }),
  onEvent: (handler: (event: Event) => void) => listen<Event>("tutor", ({ payload }) => handler(payload)),
};

use std::io;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type Result<T> = std::result::Result<T, Error>;

/// An enum of short phrases. The page gets the phrase and puts it into the learner's language; logs, agents and saved
/// files have it as it is here.
macro_rules! phrases {
    ($(#[$about:meta])* $visible:vis enum $name:ident { $($(#[$of:meta])* $variant:ident = $phrase:literal,)+ }) => {
        $(#[$about])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
        #[ts(export)]
        $visible enum $name {
            $($(#[$of])* #[serde(rename = $phrase)] $variant,)+
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                out.write_str(match self { $(Self::$variant => $phrase,)+ })
            }
        }
    };
}
pub(crate) use phrases;

phrases! {
    /// What a file operation was for. Stands after "Could not". Saved with a message that says what went wrong, so a
    /// phrase can't be altered.
    pub enum Action {
        FindNotes = "find the course notes",
        MoveNotes = "move the course notes",
        ClearNotes = "clear the course notes",
        MakeNotesFolder = "make the folder for course notes",
        FindNotesFolder = "find the folder for course notes",
        ReadProfile = "read your profile",
        SaveProfile = "save your profile",
        SaveLanguage = "save the language you chose",
        FindLessons = "look for saved lessons",
        ReadLessons = "read your saved lessons",
        SaveLessons = "save your lessons",
        RemoveCourse = "remove the course",
        BringCourseBack = "bring the course back",
        StartGit = "start Git",
        RunGit = "run Git",
        FindRepository = "find the repository",
        FindChangedFiles = "find the changed files",
        CompareFiles = "compare the files",
        MakeCopyFolder = "make a folder for the copy",
        StartCopyAgain = "start the copy again",
        SaveCopy = "save the copy",
        KeepCopy = "keep the copy",
        OpenCopy = "open the copy",
        SaveOldFiles = "save the old files",
        CheckLinks = "check the links in the copy",
        FindChanges = "look for lessons about changes",
        ReadChange = "read the saved change",
        SaveChange = "save the change",
        DeleteChange = "delete the lesson",
    }
}

/// Everything that can go wrong in normal use. The page says it in the learner's language, from the type and what
/// it is about; the messages here are for agents and logs. What the system, Git or an agent said stays as it is.
/// Saved with a message in a conversation, so a course with one that was renamed or removed could no longer be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize, TS)]
#[serde(tag = "type", content = "about", rename_all = "camelCase")]
#[ts(export, rename = "Problem")]
pub enum Error {
    #[error("Open a project first")]
    NoProject,
    #[error("The project was closed")]
    Closed,
    #[error("There is no folder at {0}")]
    NoFolder(String),
    #[error("The system doesn't let Know-Why read {0}")]
    NoAccess(String),
    #[error("There is no file at {0}")]
    NoFile(String),
    #[error("{0} is outside this project, so it isn't shown here")]
    OutsideProject(String),
    #[error("{0} is not a file")]
    NotAFile(String),
    #[error("{0} is too large to show")]
    TooLarge(String),
    #[error("{0} is not a text file")]
    NotText(String),

    #[error(
        "Install a coding agent first: OpenCode, Pi, omp, Claude Code, Codex or Kiro. Or add your own to agents.toml"
    )]
    NoAgents,
    #[error("{path} needs a correction: {reason}")]
    BrokenAgents { path: String, reason: String },
    #[error("That agent is not installed on this computer")]
    UnknownAgent,
    #[error("{0} needs you to sign in. Start it once in a terminal, sign in, then ask again")]
    SignInNeeded(String),
    #[error("{0} did not answer in time")]
    AgentTimeout(String),
    #[error("{0} stopped at once")]
    AgentStopped(String),
    #[error("{name} failed: {reason}")]
    Agent { name: String, reason: String },
    #[error("{0} doesn't offer that")]
    NotOffered(String),
    #[error("The agent finished without an answer. Try again, or pick another model")]
    NoAnswer,
    #[error("The agent declined to answer this")]
    Declined,
    #[error("The answer was cut short")]
    CutShort,
    #[error("The agent didn't finish the check")]
    CheckUnfinished,
    #[error("Another change stopped the search. Try again")]
    SearchStopped,

    #[error("Install Git first, to see what changed")]
    NoGit,
    #[error("This folder isn't in a Git repository, so there is nothing to compare it with")]
    NotInGit,
    #[error("Git couldn't do this: {0}")]
    Git(String),
    #[error("This work and {0} have no commit in common")]
    NothingInCommon(String),
    #[error("Nothing has changed there")]
    NothingChanged,
    #[error("That change no longer exists")]
    NoChange,

    #[error("The message is empty")]
    EmptyMessage,
    #[error("You have already opened this lesson")]
    LessonOpened,
    #[error("Keep your profile under {0} characters")]
    ProfileTooLong(usize),
    #[error("That conversation no longer exists")]
    NoConversation,
    #[error("There is no course on {0}")]
    NoCourse(String),
    #[error("{0} already has a course. Remove that one first, or choose another folder")]
    HasCourse(String),
    #[error("That lesson is not in the course")]
    NoLesson,
    #[error("The lesson can't be removed")]
    LessonIsPermanent,
    #[error("Wait for this answer, or stop it first")]
    StillAnswering,
    #[error("Wait for the current answer before you change who answers")]
    AgentBusy,
    #[error("Another change is still being made. Try again in a moment")]
    Paused,

    #[error("Could not {action}: {reason}")]
    Io { action: Action, reason: String },
    #[error("Could not read {path}: {reason}")]
    Unreadable { path: String, reason: String },
    #[error("Could not copy {path}: {reason}")]
    Uncopied { path: String, reason: String },
    #[error("The saved lessons in {path} can't be read: {reason}")]
    BrokenSave { path: String, reason: String },
}

impl Error {
    /// For `map_err`, so that a failed file operation says what it was for.
    pub(crate) fn io(action: Action) -> impl FnOnce(io::Error) -> Self {
        move |error| Self::Io { action, reason: error.to_string() }
    }

    /// The same for one file that can't be read.
    pub(crate) fn unreadable(path: impl Into<String>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |error| Self::Unreadable { path, reason: error.to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gets_what_went_wrong_and_not_a_sentence() {
        let error = Error::Io { action: Action::SaveLessons, reason: "disk full".to_owned() };
        assert_eq!(error.to_string(), "Could not save your lessons: disk full");
        let json =
            serde_json::json!({ "type": "io", "about": { "action": "save your lessons", "reason": "disk full" } });
        assert_eq!(serde_json::to_value(&error).unwrap(), json);
        assert_eq!(serde_json::to_value(Error::NoLesson).unwrap(), serde_json::json!({ "type": "noLesson" }));
    }
}

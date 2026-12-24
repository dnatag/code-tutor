use std::io;

use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong in normal use. The page shows these messages as they are.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Open a project first")]
    NoProject,
    #[error("The project was closed")]
    Closed,
    #[error("There is no folder at {0}")]
    NoFolder(String),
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

    #[error("Install a coding agent first: OpenCode, Pi, omp, Claude Code or Codex. Or add your own to agents.toml")]
    NoAgents,
    #[error("{path} needs a correction: {reason}")]
    BrokenAgents { path: String, reason: String },
    #[error("That agent is not installed on this computer")]
    UnknownAgent,
    #[error("{0} needs you to sign in. Start it once in a terminal, sign in, then ask again")]
    SignInNeeded(String),
    #[error("{name} did not answer in time")]
    AgentTimeout { name: String },
    #[error("{name} failed: {reason}")]
    Agent { name: String, reason: String },
    #[error("{0} doesn't offer that")]
    NotOffered(String),

    #[error("Install Git first, to see what changed")]
    NoGit,
    #[error("This folder isn't in a Git repository, so there is nothing to compare it with")]
    NotInGit,
    #[error("Git couldn't do this: {0}")]
    Git(String),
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

    #[error("Could not {action}: {source}")]
    Io { action: String, source: io::Error },
    #[error("The saved lessons in {path} can't be read: {source}")]
    BrokenSave { path: String, source: serde_json::Error },
}

/// As its message, which is all the page needs.
impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl Error {
    /// For `map_err`, so that a failed file operation says what it was for.
    pub(crate) fn io(action: impl Into<String>) -> impl FnOnce(io::Error) -> Self {
        let action = action.into();
        move |source| Self::Io { action, source }
    }
}

//! Teaches someone their own codebase through a coding agent.
//!
//! [`Tutor`] is the way in: it holds the conversations about one [`Project`] and asks an agent for
//! the answers. Nothing here knows about windows, so everything can be tested without one.

mod acp;
mod agents;
mod answer;
mod change;
mod course;
mod definitions;
mod diagram;
mod environment;
mod error;
mod folders;
mod language;
mod library;
mod notes;
mod profile;
mod project;
mod prompt;
mod sandbox;
mod seen;
mod stack;
mod store;
mod tutor;

pub use agents::{AgentConfig, AgentKind, Frontier, installed_agents};
pub use change::{
    ChangeInfo, ChangeLesson, ChangeList, Changes, FileChange, FileInChange, FoundChange, LeftOut, Numbers, Reason,
    Source,
};
pub use course::{Angle, Idea, Lesson, Offer, Progress, Refusal};
pub use definitions::Definition;
pub use diagram::{Arrow, BoxState, Diagram, DiagramBox, Flowchart, Part, Sequence, Step};
pub use environment::shell_path;
pub use error::{Action, Error, Result};
pub use folders::{Folders, Leftover};
pub use language::Language;
pub use library::{Course, CourseLesson, Library};
pub use profile::{Aim, Familiarity, Level, Profile, Skill};
pub use project::{Project, SourceFile};
pub use prompt::Question;
pub use sandbox::can_sandbox;
pub use seen::Since;
pub use stack::Technology;
pub use store::{Lines, Message, Note, Speaker, Store};
pub use tutor::{
    AgentOptions, Answering, Choice, Conversation, Correction, Doing, Event, FactCheck, Overview, Reading, Search,
    Setting, Settings, Thread, Tutor,
};

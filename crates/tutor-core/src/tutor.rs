//! The conversations about one project: one for each lesson, and one for each question about some lines.
//!
//! The app keeps its own copy of what was said, so a conversation can move to another agent or
//! outlive its session.

mod ahead;
mod check;
mod choose;
mod diagrams;
mod options;
mod rebuild;

pub use check::{Correction, FactCheck};
pub use options::{AgentOptions, Choice, Setting};
pub(crate) use rebuild::Replaced;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use agent_client_protocol::v1::schema::StopReason;
use serde::Serialize;
use tokio::sync::{Mutex as AsyncMutex, Notify, OnceCell};
use tokio::time::timeout;
use ts_rs::TS;
use uuid::Uuid;

use self::ahead::SEARCH;
use self::check::Checking;
pub use self::choose::Search;
use crate::acp::{Agent, OnProgress, Progress, Workplace};
use crate::agents::Frontier;
use crate::answer::Answer;
use crate::change::Change;
use crate::course::{self, FIRST_LESSON, Outline, Planned};
use crate::definitions::Definition;
use crate::error::{Action, phrases};
use crate::language::Language;
use crate::project::with_slashes;
use crate::seen::{Files, Seen, Since};
use crate::store::{Note, SaveFile, Saved, Talk};
use crate::{
    AgentKind, Aim, ChangeInfo, Error, Idea, Lesson, Lines, Message, Offer, Profile, Project, Question, Result,
    SourceFile, Speaker, Store, Technology, can_sandbox, diagram, notes, profile, prompt,
};

/// How long an agent may take to stop.
const STOP_LIMIT: Duration = Duration::from_secs(10);
const FIRST_MESSAGE: &str = "Teach me this project.";
const FIRST_CHANGE_MESSAGE: &str = "Teach me this change.";

phrases! {
    /// What the agent does while the learner waits.
    pub enum Doing {
        Starting = "Starting",
        /// It has been asked, and nothing has come back yet.
        Thinking = "Thinking",
        Reading = "Reading the code",
        Writing = "Writing",
        SavingNotes = "Saving notes",
        Redrawing = "Correcting the diagram",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum Event {
    /// A conversation has a new message, or an answer began or ended.
    Changed { talk: String },
    /// The list of lessons changed.
    Course,
    /// A lesson couldn't be written again, so everything is as it was before.
    Restored,
    /// An answer is growing.
    Live { talk: String, live: Answering },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Conversation {
    pub messages: Vec<Message>,
    /// The answer being written, if there is one.
    pub live: Option<Answering>,
    /// Whether the facts are right, for a written lesson.
    pub check: Option<FactCheck>,
    /// What has happened to the code behind a lesson since then. None when that isn't known.
    pub since: Option<Since>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Answering {
    pub text: String,
    pub doing: Doing,
    /// The code that it is reading, if the agent says so.
    pub reading: Option<Reading>,
    /// How long the learner has been waiting.
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Reading {
    pub path: String,
    pub line: u32,
}

/// A question about some lines, without its messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Thread {
    pub id: String,
    pub lines: Lines,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Overview {
    pub name: String,
    pub language: Language,
    /// The project's folder, with forward slashes, as in links.
    pub root: String,
    /// Empty until the learner starts.
    pub course: Vec<Lesson>,
    /// Lessons that the learner can add to the course.
    pub offers: Vec<Offer>,
    /// Ideas that the project relies on. The learner's profile says how well they know them.
    pub ideas: Vec<Idea>,
    /// Whether the agent is looking for more of them.
    pub search: Search,
    /// Whether the agent is choosing the lessons after the first one.
    pub planning: bool,
    /// Whether it has chosen them.
    pub planned: bool,
    /// The id of the lesson that the learner opened last.
    pub reading: Option<String>,
    /// What the learner knows, in every project.
    pub profile: Profile,
    /// What they want from this one.
    pub aim: Aim,
    /// Whether the system stops agents from changing the project.
    pub sandboxed: bool,
    pub agent: String,
    /// The names of the model and thinking level in use, if known.
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub agents: Vec<Choice>,
    pub threads: Vec<Thread>,
    /// Set when this is a lesson about a change, and not a course.
    pub change: Option<ChangeInfo>,
}

/// What a tutor needs besides the project.
pub struct Settings {
    pub agents: Vec<AgentKind>,
    /// The models that need no help with the instructions.
    pub frontier: Frontier,
    pub store: Store,
    /// The folder for course notes and the learner's profile.
    pub notes: PathBuf,
    /// The PATH that agents run with.
    pub search_path: String,
    pub on_event: Box<dyn Fn(Event) + Send + Sync>,
}

/// Teaches one project. Clones share the same conversations.
#[derive(Clone)]
pub struct Tutor {
    shared: Arc<Shared>,
}

/// The place of an agent, empty until it has started.
type Slot = Arc<AsyncMutex<Option<Arc<Agent>>>>;

struct Shared {
    project: Project,
    kinds: Vec<AgentKind>,
    frontier: Frontier,
    notes: PathBuf,
    /// This project's file in `notes`. Chosen once, because two sessions that start together must not both make it.
    notes_file: OnceCell<PathBuf>,
    search_path: String,
    on_event: Box<dyn Fn(Event) + Send + Sync>,
    /// Held while saving, so an older copy can't be written over a newer one. None once closed, when another
    /// tutor may have the project open.
    file: AsyncMutex<Option<SaveFile>>,
    /// Each is held while that agent starts, so it isn't started twice.
    agents: Mutex<HashMap<String, Slot>>,
    state: Mutex<State>,
    /// Told when a turn ends and when the project is being closed.
    changed: Notify,
}

/// Everything that changes while teaching. Decisions that depend on each other take the lock once.
struct State {
    /// What the learner chose for new courses. This one has its own in `saved`.
    language: Language,
    /// Whether this is about a change, which has one lesson and never another one ahead.
    one_lesson: bool,
    saved: Saved,
    profile: Profile,
    /// How the last search for lessons ended.
    search: Search,
    /// How often the list of lessons has changed, by the learner or by an answer. An answer that began before the last
    /// time doesn't know it.
    choices: usize,
    /// Whether the learner has the list of lessons open.
    choosing: bool,
    /// Answers being written, by conversation.
    turns: HashMap<String, Turn>,
    /// Sessions that are ready to use, by session id.
    open: HashMap<String, Arc<Agent>>,
    /// What each agent last offered, by agent id.
    options: HashMap<String, AgentOptions>,
    /// Checks of lessons that are under way or failed.
    checks: HashMap<String, Checking>,
    /// Set when the project is being closed, so that nothing new begins.
    closing: bool,
    /// Set by [`Pause`], so that nothing begins with something that is just being changed.
    paused: bool,
}

struct Turn {
    answer: Answer,
    doing: Doing,
    reading: Option<Reading>,
    began: Instant,
    /// Known once the agent is ready.
    session: Option<String>,
    /// The last course given in this answer.
    course: Option<Outline>,
    /// [`State::choices`] when it began.
    choices: usize,
    /// The lessons when it began, which are those that the agent's numbers are about.
    titles: Vec<String>,
    /// Titles that a check has corrected since it began, from the old to the new one.
    renamed: Vec<(String, String)>,
    cancelled: bool,
    /// What the agent answers when it is asked for better diagrams. The learner doesn't see it.
    redrawn: Option<Answer>,
    /// The answer after its diagrams were checked.
    checked: Option<String>,
}

impl Turn {
    fn now_does(&mut self, doing: Doing, reading: Option<Reading>) {
        (self.doing, self.reading) = (doing, reading);
    }

    fn shown(&self) -> Answering {
        Answering {
            text: diagram::for_page(self.checked.as_ref().unwrap_or(&self.answer.text())),
            doing: self.doing,
            reading: self.reading.clone(),
            seconds: self.began.elapsed().as_secs().try_into().unwrap_or(u32::MAX),
        }
    }
}

/// A session that is ready for a prompt.
struct Ready {
    agent: Arc<Agent>,
    session: String,
    /// The agent has not seen this conversation yet.
    fresh: bool,
}

impl State {
    /// What agents are told about the learner.
    fn learner(&self) -> String {
        profile::learner(&self.profile, &self.saved.aim)
    }

    fn talk(&self, id: &str) -> Option<&Talk> {
        self.saved.talks.iter().find(|talk| talk.id == id)
    }

    fn talk_mut(&mut self, id: &str) -> Option<&mut Talk> {
        self.saved.talks.iter_mut().find(|talk| talk.id == id)
    }

    fn planned(&self, id: &str) -> Option<&Planned> {
        self.saved.course.iter().find(|lesson| lesson.id == id)
    }

    /// The lesson that a question about some lines belongs to.
    fn lesson_of(&self, question: &Talk) -> Option<&Talk> {
        let asked_in = question.lesson.as_deref().and_then(|lesson| self.talk(lesson));
        asked_in.or_else(|| self.talk(FIRST_LESSON))
    }

    /// Takes over the course in the answer to a conversation, if it is new. True when that changed something.
    fn take_course(&mut self, id: &str) -> bool {
        let Some(turn) = self.turns.get_mut(id) else { return false };
        let Some(mut outline) = turn.answer.course().filter(|outline| turn.course.as_ref() != Some(outline)) else {
            return false;
        };
        turn.course = Some(outline.clone());
        course::rename(&mut outline.lessons, &turn.renamed);
        let numbered = match outline.lessons.as_slice() {
            lessons if id != SEARCH && !lessons.is_empty() => {
                lessons.iter().map(|lesson| lesson.title.clone()).collect()
            }
            _ => turn.titles.clone(),
        };
        let is_late = turn.choices != self.choices;
        let before = course::told(&self.saved.course, &self.saved.offers);
        let revised = self.revise_course(id, outline, &numbered, is_late);
        if before != course::told(&self.saved.course, &self.saved.offers) {
            self.choices += 1;
            if let Some(turn) = self.turns.get_mut(id).filter(|_| !is_late) {
                turn.choices = self.choices; // It knows its own list.
            }
        }
        revised
    }

    /// Takes over a list from an answer. `numbered` are the lessons that its numbers are about, and `is_late` says that
    /// the learner has changed the course since the answer began.
    fn revise_course(&mut self, id: &str, mut outline: Outline, numbered: &[String], is_late: bool) -> bool {
        if !ahead::is_hidden(id) && self.planned(id).is_none() {
            return false;
        }
        let Saved { course, offers, ideas, talks, planned, .. } = &mut self.saved;
        if self.one_lesson {
            // Later lists are a mistake of the agent: there is nothing to add to.
            let named =
                course.first_mut().filter(|lesson| lesson.title.is_empty()).zip(outline.lessons.into_iter().next());
            return named.map(|(lesson, chosen)| lesson.title = chosen.title).is_some();
        }
        if id == SEARCH {
            // It only offers. The course belongs to the learner.
            let mut found = outline.offers.unwrap_or(outline.lessons);
            course::leave_refused(&mut found, offers);
            let before = offers.len();
            course::offer(offers, course, numbered, Some(found), false);
            self.search = if offers.len() == before { Search::Nothing } else { Search::Idle };
            return true;
        }
        let has_plan = !outline.lessons.is_empty() || outline.offers.as_ref().is_some_and(|offers| !offers.is_empty());
        if let Some(new) = outline.ideas {
            *ideas = new;
        }
        // The course belongs to the learner. An agent changes it only when they ask in a chat, and otherwise adds to it.
        let asked =
            !is_late && talks.iter().any(|talk| talk.id == id && !ahead::is_hidden(id) && talk.messages.len() > 1);
        if !asked {
            course::leave_refused(&mut outline.lessons, offers);
        }
        // Until the learner has added something, there is only the first lesson, and the list may say more about it.
        let is_new = !is_late && course.len() == 1 && (id == ahead::PLAN || course[0].title.is_empty());
        let replaces = asked || is_new;
        let has_talk = |lesson: &str| talks.iter().any(|talk| talk.id == lesson);
        let mut left_out = Vec::new();
        if !replaces {
            course::extend(course, offers, outline.lessons, numbered, has_talk);
        } else if !outline.lessons.is_empty() {
            left_out = course::revise(course, offers, outline.lessons, numbered, has_talk);
        }
        course::offer(offers, course, numbered, outline.offers, asked);
        // The agent may have forgotten them, so the learner can add them again.
        let is_same = replaces && left_out.is_empty() && course::titles(course) == numbered;
        course::keep_left_out(offers, left_out);
        if id == ahead::PLAN && has_plan {
            *planned = Some(true);
        }
        let told = course::told(course, offers);
        if let Some(talk) = self.talk_mut(id) {
            // When the course isn't what the agent said, it has to hear so before it makes another list.
            talk.course = is_same.then_some(told);
        }
        true
    }

    fn is_open(&self, session: &str, agent: &Arc<Agent>) -> bool {
        self.open.get(session).is_some_and(|owner| Arc::ptr_eq(owner, agent))
    }

    /// Adds the learner's message and marks the conversation as being answered.
    fn begin(&mut self, id: &str, asked: Message) -> Result<()> {
        if self.turns.contains_key(id) {
            return Err(Error::StillAnswering);
        }
        let talk = self.talk_mut(id).ok_or(Error::NoConversation)?;
        talk.messages.push(asked);
        let turn = Turn {
            answer: Answer::default(),
            doing: Doing::Starting,
            reading: None,
            began: Instant::now(),
            session: None,
            course: None,
            choices: self.choices,
            titles: course::titles(&self.saved.course),
            renamed: Vec::new(),
            cancelled: false,
            redrawn: None,
            checked: None,
        };
        self.turns.insert(id.to_owned(), turn);
        Ok(())
    }

    /// Adds a conversation for a lesson that has none, and returns the request for it.
    fn begin_lesson(&mut self, at: usize) -> String {
        let lesson = &self.saved.course[at];
        let (id, request) = (lesson.id.clone(), prompt::teach(at + 1, &lesson.title));
        self.saved.talks.push(Talk { id: id.clone(), ..Talk::default() });
        self.begin(&id, Message::new(Speaker::You, &request)).expect("a new conversation isn't being answered");
        request
    }

    /// The lesson's session, if a new question can start from a copy of it.
    fn lesson_to_fork(&self, id: &str, agent: &Arc<Agent>) -> Option<String> {
        let asked = self.talk(id)?;
        let lesson = self.lesson_of(asked)?;
        let session = lesson.session.clone()?;
        let can = (asked.lines.is_some() || ahead::is_hidden(id))
            && asked.messages.len() <= 1
            && agent.can_fork()
            && self.is_open(&session, agent)
            && !self.turns.contains_key(&lesson.id);
        can.then_some(session)
    }
}

impl Tutor {
    pub async fn open(project: Project, settings: Settings) -> Result<Self> {
        let Settings { agents: kinds, frontier, store, notes, search_path, on_event } = settings;
        let first = kinds.first().ok_or(Error::NoAgents)?;
        tokio::fs::create_dir_all(&notes).await.map_err(Error::io(Action::MakeNotesFolder))?;
        // The sandbox and permission checks compare real paths.
        let notes = dunce::canonicalize(notes).map_err(Error::io(Action::FindNotesFolder))?;
        let profile = profile::read(&notes).await?;
        let (file, saved) = store.find(&project).await?;
        let mut saved = saved.unwrap_or_else(|| Saved::new(project.root(), &first.id));
        saved.restore();
        saved.use_notes(&notes);
        if !kinds.iter().any(|kind| kind.id == saved.agent) {
            saved.agent = first.id.clone();
        }
        ahead::forget_unfinished(&mut saved);
        let state = State {
            language: Language::default(),
            one_lesson: project.change().is_some(),
            saved,
            profile,
            turns: HashMap::new(),
            open: HashMap::new(),
            options: HashMap::new(),
            checks: HashMap::new(),
            search: Search::Idle,
            choices: 0,
            choosing: false,
            closing: false,
            paused: false,
        };
        Ok(Self {
            shared: Arc::new(Shared {
                project,
                kinds,
                frontier,
                notes,
                notes_file: OnceCell::new(),
                search_path,
                on_event,
                file: AsyncMutex::new(Some(file)),
                agents: Mutex::default(),
                state: Mutex::new(state),
                changed: Notify::new(),
            }),
        })
    }

    pub fn overview(&self) -> Overview {
        let state = self.shared.state();
        let agent = &state.saved.agent;
        let kind = self.shared.kinds.iter().find(|kind| kind.id == *agent);
        let (model, thinking) = kind.map(|kind| state.in_use(kind)).unwrap_or_default();
        let threads = state
            .saved
            .talks
            .iter()
            .filter_map(|talk| Some(Thread { id: talk.id.clone(), lines: talk.lines.clone()? }));
        Overview {
            name: self.shared.project.name(),
            language: if state.saved.course.is_empty() { state.language } else { state.saved.language },
            root: with_slashes(self.shared.project.root()),
            course: state
                .saved
                .course
                .iter()
                .map(|lesson| Lesson {
                    id: lesson.id.clone(),
                    title: lesson.title.clone(),
                    why: lesson.why.clone(),
                    angle: lesson.angle,
                    builds_on: lesson.builds_on.clone(),
                    progress: state.progress(&lesson.id),
                })
                .collect(),
            offers: state.saved.offers.clone(),
            ideas: state.saved.ideas.clone(),
            search: state.search(),
            planning: state.is_planning(),
            planned: state.saved.planned == Some(true),
            reading: state.reading().map(|lesson| lesson.id.clone()),
            profile: state.profile.clone(),
            aim: state.saved.aim.clone(),
            sandboxed: can_sandbox(),
            agent: agent.clone(),
            model,
            thinking,
            agents: self
                .shared
                .kinds
                .iter()
                .map(|kind| Choice { value: kind.id.clone(), name: kind.name.clone() })
                .collect(),
            threads: threads.collect(),
            change: self.shared.project.change().map(|change| {
                let lesson = state.talk(FIRST_LESSON).map(|talk| talk.messages.as_slice()).unwrap_or_default();
                let said = lesson.iter().filter(|message| message.from == Speaker::Tutor);
                ChangeInfo::new(
                    &self.shared.project,
                    change,
                    &said.map(|message| message.text.as_str()).collect::<Vec<_>>().join("\n"),
                )
            }),
        }
    }

    pub fn project(&self) -> &Project {
        &self.shared.project
    }

    pub async fn files(&self) -> Vec<String> {
        let project = self.shared.project.clone();
        let listing = tokio::task::spawn_blocking(move || project.files());
        listing.await.expect("listing files does not panic")
    }

    /// Where a name in the file `from` is defined, the likeliest place first.
    pub async fn definitions(&self, name: &str, from: &str) -> Vec<Definition> {
        let (project, name, from) = (self.shared.project.clone(), name.to_owned(), from.to_owned());
        let search = tokio::task::spawn_blocking(move || project.definitions(&name, &from));
        search.await.expect("looking for definitions does not panic")
    }

    pub async fn read(&self, path: &str) -> Result<SourceFile> {
        self.shared.project.read(path).await
    }

    /// A conversation that hasn't started yet is empty. The links of a lesson lead to where the code is now, which
    /// this reads from the disk.
    pub fn conversation(&self, id: &str) -> Conversation {
        // All of it at once, because an answer can end while the code is read.
        let state = self.shared.state();
        let mut messages = state.talk(id).map(|talk| talk.messages.clone()).unwrap_or_default();
        // A lesson about a change has its own copy of the code, which never changes.
        let frozen = state.one_lesson && state.lesson_text(id).is_some();
        let mut since = frozen.then(Since::default);
        let seen = state.lesson_text(id).and_then(|_| state.talk(id)?.seen.clone()).filter(|_| !frozen);
        let live = state.turns.get(id).map(Turn::shown);
        let check = state.fact_check(id);
        drop(state); // Others must not wait for the disk.
        if let Some(seen) = seen {
            let (text, news) = seen.compare(&mut Files::new(&self.shared.project), &messages[1].text);
            messages[1].text = text;
            since = Some(news);
        }
        for message in messages.iter_mut().filter(|message| message.from == Speaker::Tutor) {
            message.text = diagram::for_page(&message.text);
        }
        if live.is_none() && messages.last().is_some_and(|last| last.from == Speaker::You) {
            messages.push(Message { note: Some(Note::Unanswered), ..Message::new(Speaker::Tutor, "") });
        }
        Conversation { messages, live, check, since }
    }

    /// The lessons that link to code that has changed or is gone. Reads that code from the disk.
    pub fn outdated_lessons(&self) -> Vec<String> {
        let lessons: Vec<(String, String, Seen)> = {
            let state = self.shared.state();
            let written = |lesson: &Planned| {
                let text = state.lesson_text(&lesson.id)?.to_owned();
                Some((lesson.id.clone(), text, state.talk(&lesson.id)?.seen.clone()?))
            };
            state.saved.course.iter().filter(|_| !state.one_lesson).filter_map(written).collect()
        };
        let mut files = Files::new(&self.shared.project);
        let outdated =
            |(id, text, seen): (String, String, Seen)| seen.compare(&mut files, &text).1.is_outdated().then_some(id);
        lessons.into_iter().filter_map(outdated).collect()
    }

    /// Starts the course. Does nothing when it has already started.
    pub async fn start(&self) -> Result<()> {
        let first = if self.shared.project.change().is_some() { FIRST_CHANGE_MESSAGE } else { FIRST_MESSAGE };
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            if !state.saved.course.is_empty() {
                return Ok(());
            }
            state.saved.language = state.language;
            state.saved.course.push(Planned::new(FIRST_LESSON, ""));
            state.saved.talks.push(Talk { id: FIRST_LESSON.to_owned(), ..Talk::default() });
            state.begin(FIRST_LESSON, Message::new(Speaker::You, first))?;
        }
        self.answer(FIRST_LESSON, first.to_owned()).await
    }

    /// Plans the lessons after the first one, if that didn't happen by itself.
    pub fn plan(&self) {
        let begun = self.shared.state().begin_plan();
        self.shared.launch_ahead(begun);
    }

    /// Opens a lesson from the course, and starts it if it isn't written yet.
    pub async fn open_lesson(&self, id: &str) -> Result<()> {
        let request = {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            let at = state.saved.course.iter().position(|lesson| lesson.id == id).ok_or(Error::NoLesson)?;
            state.saved.course[at].prepared = false;
            state.saved.reading = Some(id.to_owned());
            state.choosing = false;
            if let Some(turn) = state.turns.get_mut(id) {
                turn.began = Instant::now(); // It was written ahead, and nobody waited for it until now.
            }
            state.talk(id).is_none().then(|| state.begin_lesson(at))
        };
        match request {
            Some(request) => self.answer(id, request).await,
            None => {
                self.shared.work_ahead();
                self.shared.save().await
            }
        }
    }

    /// Finishes a lesson and opens the one after it, whose id it returns.
    pub async fn finish_lesson(&self, id: &str) -> Result<Option<String>> {
        let next = {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            if state.turns.contains_key(id) {
                return Err(Error::StillAnswering);
            }
            let course = &mut state.saved.course;
            let at = course.iter().position(|lesson| lesson.id == id).ok_or(Error::NoLesson)?;
            course[at].done = true;
            course.get(at + 1).map(|lesson| lesson.id.clone())
        };
        self.shared.save().await?;
        if let Some(next) = &next {
            self.open_lesson(next).await?;
        }
        Ok(next)
    }

    pub async fn say(&self, id: &str, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::EmptyMessage);
        }
        let prompt = {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            state.begin(id, Message::new(Speaker::You, text))?;
            let talk = state.talk(id).filter(|talk| talk.lines.is_some());
            let has_compared =
                talk.is_some_and(|talk| talk.messages.iter().any(|said| said.note == Some(Note::AnotherWay)));
            match talk {
                Some(_) if has_compared => format!("{text}{}{}", prompt::side_rules(true), prompt::COMPARISON_RULE),
                Some(_) => format!("{text}{}", prompt::side_rules(true)),
                None => prompt::chat(text),
            }
        };
        self.answer(id, prompt).await
    }

    /// Compares the lines of a question with another way, which the agent finds when `wish` is empty.
    pub async fn another_way(&self, id: &str, wish: &str) -> Result<()> {
        let wish = wish.trim();
        let prompt = {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            let lines = state.talk(id).and_then(|talk| talk.lines.clone()).ok_or(Error::NoConversation)?;
            state.begin(id, Message { note: Some(Note::AnotherWay), ..Message::new(Speaker::You, wish) })?;
            prompt::another_way(self.shared.project.root(), &lines, wish)
        };
        self.answer(id, prompt).await
    }

    pub async fn lab_topics(&self, id: &str) -> Result<()> {
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            let asked = Message::new(Speaker::You, "Suggest some experiments for the lab");
            state.begin(id, Message { note: Some(Note::LabTopics), ..asked })?;
        }
        self.answer(id, prompt::lab_topics()).await
    }

    /// Does an experiment in the chat of a lesson, one of the agent's or the learner's own. An empty guess means that
    /// they skipped it.
    pub async fn lab(&self, id: &str, topic: &str, guess: &str) -> Result<()> {
        let (topic, guess) = (topic.trim(), Some(guess.trim()).filter(|guess| !guess.is_empty()));
        if topic.is_empty() {
            return Err(Error::EmptyMessage);
        }
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            let about = Some(Note::Lab(guess.map(str::to_owned)));
            state.begin(id, Message { note: about, ..Message::new(Speaker::You, topic) })?;
        }
        self.answer(id, prompt::lab(topic, guess)).await
    }

    /// Asks about some lines, while a lesson is open.
    ///
    /// The lines come with their text, because the file may have changed since the learner opened it.
    pub async fn explain(&self, lines: Lines, question: &Question, lesson: Option<&str>) -> Result<Thread> {
        let (shown, asked) = (question.message(), question.asked());
        if shown.text.is_empty() {
            return Err(Error::EmptyMessage);
        }
        let about = prompt::about_lines(self.shared.project.root(), &lines);
        let text = format!("{asked}\n\n{about}{}", prompt::side_rules(*question != Question::Summary));
        let id = Uuid::new_v4().to_string();
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            let lesson = lesson.map(str::to_owned);
            state.saved.talks.push(Talk { id: id.clone(), lines: Some(lines.clone()), lesson, ..Talk::default() });
            state.begin(&id, shown)?;
        }
        self.answer(&id, text).await?;
        Ok(Thread { id, lines })
    }

    /// Stops the answer being written, if there is one.
    pub fn stop(&self, id: &str) -> Result<()> {
        self.shared.cancel(id)
    }

    pub async fn remove(&self, id: &str) -> Result<()> {
        if self.shared.state().planned(id).is_some() {
            return Err(Error::LessonIsPermanent);
        }
        self.shared.cancel(id)?;
        self.shared.state().saved.talks.retain(|talk| talk.id != id);
        self.shared.save().await
    }

    pub async fn stack(&self) -> Vec<Technology> {
        let project = self.shared.project.clone();
        let looking = tokio::task::spawn_blocking(move || project.stack());
        looking.await.expect("looking at the files does not panic")
    }

    /// Saves what the learner knows. Sessions that are under way hear about it with the next message.
    pub async fn use_profile(&self, profile: &Profile) -> Result<Profile> {
        let profile = profile::write(&self.shared.notes, profile).await?;
        self.shared.state().profile.clone_from(&profile);
        Ok(profile)
    }

    /// Chooses the language of the next course. One that has begun stays in its own, so that it never becomes a mix.
    pub fn use_language(&self, language: Language) {
        self.shared.state().language = language;
    }

    pub async fn use_aim(&self, aim: Aim) -> Result<()> {
        self.shared.state().saved.aim = aim;
        self.shared.save().await
    }

    /// Stops every answer and agent, and saves.
    pub async fn close(&self) -> Result<()> {
        {
            let mut state = self.shared.state();
            state.closing = true;
            for turn in state.turns.values_mut() {
                turn.cancelled = true;
            }
        }
        self.shared.changed.notify_waiters(); // An agent that is still starting gives up.
        let agents = std::mem::take(&mut *self.shared.agents());
        for agent in agents.into_values() {
            if let Some(agent) = agent.lock().await.take() {
                agent.stop().await;
            }
        }
        // An answer that doesn't end is saved as far as it got.
        let _ended = self.shared.until(|state| state.turns.is_empty()).await;
        if let Err(error) = self.shared.save().await {
            // It stays open, so that nothing is lost. The checks have ended with their agents.
            let mut state = self.shared.state();
            state.closing = false;
            state.checks.retain(|_, check| !matches!(check, Checking::Running { .. }));
            drop(state);
            return Err(error);
        }
        self.shared.file.lock().await.take();
        Ok(())
    }

    /// Answers in the background. The page hears about it through events.
    async fn answer(&self, id: &str, text: String) -> Result<()> {
        if let Err(error) = self.shared.save().await {
            self.shared.state().turns.remove(id);
            return Err(error);
        }
        self.shared.launch(id, text);
        Ok(())
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("nothing panics while holding the state")
    }

    async fn save(&self) -> Result<()> {
        let file = self.file.lock().await;
        let Some(file) = &*file else { return Ok(()) };
        let saved = self.state().saved.clone();
        file.save(&saved).await
    }

    fn agents(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.agents.lock().expect("nothing panics while holding the agents")
    }

    /// Waits for turns to end. False when that takes too long.
    async fn until(&self, done: impl Fn(&State) -> bool) -> bool {
        timeout(STOP_LIMIT, self.wait_for(done)).await.is_ok()
    }

    /// Waits for the end of turns or of the project.
    async fn wait_for(&self, done: impl Fn(&State) -> bool) {
        loop {
            let changed = self.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable(); // Before looking, so that a change in between isn't missed.
            if done(&self.state()) {
                return;
            }
            changed.await;
        }
    }

    /// Answers a turn that has begun, in the background.
    fn launch(self: &Arc<Self>, id: &str, text: String) {
        let (shared, id) = (Arc::clone(self), id.to_owned());
        tokio::spawn(async move { shared.run(&id, text).await });
    }

    fn cancel(&self, id: &str) -> Result<()> {
        let running = {
            let mut state = self.state();
            let Some(turn) = state.turns.get_mut(id) else { return Ok(()) };
            turn.cancelled = true;
            let session = turn.session.clone();
            session.and_then(|session| Some((Arc::clone(state.open.get(&session)?), session)))
        };
        match running {
            Some((agent, session)) => agent.cancel(&session),
            None => Ok(()), // Still starting. The turn ends before it asks anything.
        }
    }

    fn progress(&self, session: &str, progress: Progress) {
        // Looked up first, because others must not wait for the disk.
        let reading = match &progress {
            Progress::ToolCall { writes: false, place: Some(place) } | Progress::Place(place) => {
                self.project.code_at(&place.path, place.line)
            }
            _ => None,
        };
        let (event, revised) = {
            let mut state = self.state();
            if let Some(answer) = state.check_in(session) {
                match progress {
                    Progress::Text { message, text } => answer.add(message, &text),
                    Progress::ToolCall { .. } => answer.tool_ran(),
                    Progress::Place(_) => {}
                }
                return;
            }
            let turn = state.turns.iter_mut().find(|(_, turn)| turn.session.as_deref() == Some(session));
            let Some((id, turn)) = turn else { return };
            if let Some(redrawn) = &mut turn.redrawn {
                match progress {
                    Progress::Text { message, text } => redrawn.add(message, &text),
                    Progress::ToolCall { .. } => redrawn.tool_ran(),
                    Progress::Place(_) => {}
                }
                return;
            }
            match progress {
                Progress::Text { message, text } => {
                    turn.answer.add(message, &text);
                    turn.now_does(Doing::Writing, None);
                }
                Progress::ToolCall { writes, place } => {
                    turn.answer.tool_ran();
                    // Claude Code names a file a moment after the call. Until then, the last one stays, or its link
                    // would be gone before anybody can click it.
                    let last = turn.reading.take().filter(|_| !writes && place.is_none());
                    turn.now_does(if writes { Doing::SavingNotes } else { Doing::Reading }, reading.or(last));
                }
                // The notes have a place too, and news about a file can come after the agent has gone on.
                Progress::Place(_) if turn.doing != Doing::Reading => return,
                // None for a place that isn't shown, such as a folder, because the last file would then be untrue.
                Progress::Place(_) => turn.reading = reading,
            }
            let event = Event::Live { talk: id.clone(), live: turn.shown() };
            let id = id.clone();
            // Nobody sees the others yet, and an agent may send a better list before it ends.
            (event, !state.is_ahead(&id) && state.take_course(&id))
        };
        (self.on_event)(event);
        if revised {
            (self.on_event)(Event::Course);
        }
    }

    async fn run(self: Arc<Self>, id: &str, text: String) {
        (self.on_event)(Event::Changed { talk: id.to_owned() });
        let ended = self.ask(id, text).await;
        let revised = {
            let mut state = self.state();
            // The list in an answer that broke off may be only half there.
            if let Some(turn) = state.turns.get_mut(id).filter(|_| matches!(ended, Ok(StopReason::EndTurn))) {
                turn.answer.finish();
            }
            state.take_course(id)
        };
        if revised {
            (self.on_event)(Event::Course);
        }
        if matches!(ended, Ok(StopReason::EndTurn)) {
            self.check_diagrams(id).await;
        }
        if let Some(turn) = self.state().turns.get_mut(id).filter(|turn| turn.checked.is_none()) {
            // It ended early, so there is nobody to ask for a better diagram.
            turn.checked = Some(diagram::check(&turn.answer.text(), |link| self.project.has_code(link)).text);
        }
        let next = {
            let mut state = self.state();
            let Some(turn) = state.turns.remove(id) else { return };
            let said = turn.checked.unwrap_or_else(|| turn.answer.text());
            let note = match ended {
                // Stopped while the agent only drew again, so the answer itself is complete.
                Ok(StopReason::EndTurn) if turn.redrawn.is_some() => None,
                _ if turn.cancelled => Some(Note::Stopped),
                Ok(StopReason::EndTurn) if !said.is_empty() => None,
                Ok(StopReason::EndTurn) if turn.course.is_some() => Some(Note::ListOnly),
                Ok(StopReason::EndTurn) => Some(Note::Failed(Error::NoAnswer)),
                Ok(StopReason::Refusal) => Some(Note::Failed(Error::Declined)),
                Ok(_) => Some(Note::Failed(Error::CutShort)),
                Err(error) => Some(Note::Failed(error)),
            };
            if id == SEARCH && turn.course.is_none() {
                state.search = match &note {
                    Some(Note::Stopped) => Search::Failed(Error::SearchStopped),
                    Some(Note::Failed(error)) => Search::Failed(error.clone()),
                    _ => Search::Nothing,
                };
            }
            let (ahead, worked, planned) =
                (state.is_ahead(id), note.is_none(), state.saved.planned == Some(true) && !turn.cancelled);
            let dropped = state.is_dropped(id);
            let rebuilt = state.saved.replaced.as_ref().filter(|replaced| replaced.lesson.id == id);
            let new_course = worked && rebuilt.is_some_and(|replaced| replaced.course.is_some());
            let failed_again = !worked && rebuilt.is_some();
            let note = note.map(|note| match note {
                Note::Failed(error) if failed_again => Note::Restored(error),
                _ if failed_again => Note::Restored(Error::NoAnswer), // Only a list isn't a lesson.
                note => note,
            });
            let title = course::title_in(&said).filter(|_| worked);
            let text = if failed_again { String::new() } else { said };
            if failed_again {
                state.saved.restore();
            } else if rebuilt.is_some() {
                state.keep_rebuilt(id);
            }
            if let (Some(title), Some(lesson)) = (title, state.saved.course.iter_mut().find(|it| it.id == id))
                && lesson.title.is_empty()
            {
                lesson.title = title; // The agent forgot the block. Without a title, nothing is planned after it.
            }
            // Where they are now, so that they read what went wrong.
            let id = if failed_again { state.saved.reading.clone().unwrap_or(id.to_owned()) } else { id.to_owned() };
            let id = id.as_str();
            if failed_again && turn.cancelled {
                // They stopped it themselves, so there is nothing to explain.
            } else if ahead::is_hidden(id) || (ahead && !worked) || (dropped && !state.is_offered(id)) {
                // Nobody has seen it, so a lesson that didn't work is as good as new.
                state.saved.talks.retain(|talk| talk.id != id);
                for lesson in state.saved.course.iter_mut().filter(|lesson| lesson.id == id) {
                    lesson.prepared = false;
                }
            } else if let Some(talk) = state.talk_mut(id) {
                // The learner may have removed this conversation meanwhile.
                talk.messages.push(Message { note, ..Message::new(Speaker::Tutor, text) });
            }
            let check = if worked { state.begin_check(id) } else { None };
            // Under the same lock, so the page never sees a course that seems to have stopped growing. After a
            // failure the learner's next step tries again, because trying at once could go on forever.
            let go_on = match id {
                ahead::PLAN => planned,
                SEARCH => !turn.cancelled, // The next lesson doesn't need what it found.
                _ => worked || dropped,
            };
            (if go_on { state.begin_ahead() } else { None }, new_course, failed_again, check)
        };
        let (next, new_course, restored, check) = next;
        let mut problem = self.save().await.err().map(Note::NotSaved);
        if new_course && problem.is_none() {
            problem = self.clear_notes().await.err().map(Note::Problem);
        }
        self.changed.notify_waiters();
        self.launch_ahead(next);
        self.launch_check(check);
        if problem.is_some()
            && let Some(talk) = self.state().talk_mut(id)
        {
            talk.messages.push(Message { note: problem, ..Message::new(Speaker::Tutor, "") });
        }
        (self.on_event)(Event::Changed { talk: id.to_owned() });
        (self.on_event)(if restored { Event::Restored } else { Event::Course });
    }

    /// The project's notes file. None for a change, because it would mix with what the notes say about the project.
    async fn notes_file(&self) -> Result<Option<&Path>> {
        if self.project.change().is_some() {
            return Ok(None);
        }
        let file = self.notes_file.get_or_try_init(|| notes::file_for(&self.notes, &self.project)).await?;
        Ok(Some(file))
    }

    async fn clear_notes(&self) -> Result<()> {
        match self.notes_file().await? {
            Some(file) => notes::clear(file, self.project.root()).await,
            None => Ok(()),
        }
    }

    async fn ask(self: &Arc<Self>, id: &str, text: String) -> Result<StopReason> {
        let Ready { agent, session, fresh } = self.session_for(id).await?;
        let notes_file = self.notes_file().await?;
        let (prompt, background, untold) = {
            let mut state = self.state();
            let background = state.learner();
            let state = &mut *state;
            let turn = state.turns.get_mut(id).ok_or(Error::NoConversation)?;
            if turn.cancelled {
                return Ok(StopReason::Cancelled);
            }
            turn.session = Some(session.clone());
            turn.now_does(Doing::Thinking, None);
            if !ahead::is_hidden(id) {
                // The prompt has the course as it is now. That of a hidden conversation was made when it began.
                (turn.choices, turn.titles) = (state.choices, course::titles(&state.saved.course));
            }
            let talk = state.talk(id).ok_or(Error::NoConversation)?;
            let told = state.planned(id).map(|_| course::told(&state.saved.course, &state.saved.offers));
            let is_lesson = told.is_some() && talk.messages.len() < 2;
            let text = if is_lesson && !state.has_frontier_model(agent.kind(), &self.frontier) {
                format!("{text}\n\n{}", prompt::checklist(state.one_lesson, state.saved.language))
            } else {
                text
            };
            let prompt = if fresh {
                self.introduction(notes_file, talk, state, &text)
            } else {
                let new_background = talk.background.as_deref().unwrap_or_default() != background;
                let corrections =
                    talk.corrections.as_ref().or(state.lesson_of(talk).and_then(|it| it.corrections.as_ref()));
                let news = [
                    corrections.filter(|_| talk.untold).map(|corrections| prompt::corrected(corrections)),
                    new_background.then(|| prompt::background_changed(&background)),
                    (talk.course != told && !state.one_lesson)
                        .then(|| prompt::course_rules(&state.saved.course, &state.saved.offers)),
                    Some(text),
                ];
                news.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
            };
            let talk = state.talk_mut(id).ok_or(Error::NoConversation)?;
            talk.course = told;
            // Before the answer, because a check may end meanwhile and find something new.
            (prompt, background, std::mem::take(&mut talk.untold))
        };
        (self.on_event)(Event::Changed { talk: id.to_owned() });
        let ended = agent.prompt(&session, prompt).await;
        if let Some(talk) = self.state().talk_mut(id) {
            match ended {
                Ok(_) => talk.background = Some(background),
                Err(_) => talk.untold |= untold,
            }
        }
        ended
    }

    /// The first prompt of a session, with everything the agent missed.
    fn introduction(&self, notes_file: Option<&Path>, talk: &Talk, state: &State, text: &str) -> String {
        let root = self.project.root();
        let mut parts = vec![prompt::instructions(root, notes_file, &state.learner())];
        parts.extend(state.saved.language.rules().map(str::to_owned));
        if state.one_lesson {
            parts.push(prompt::about_change(root));
        }
        let others: Vec<&[Message]> = if talk.lines.is_some() {
            state.lesson_of(talk).map(|lesson| lesson.messages.as_slice()).into_iter().collect()
        } else {
            if state.one_lesson {
                parts.push(prompt::change_rules());
            } else if !ahead::is_hidden(&talk.id) {
                parts.push(prompt::course_rules(&state.saved.course, &state.saved.offers));
            }
            // Not those that the learner has skipped or not opened yet. In the order of the course, because one that was
            // written again is the last of the talks.
            let taught = state.saved.course.iter().filter(|lesson| lesson.id != talk.id && !lesson.prepared);
            taught.filter_map(|lesson| state.talk(&lesson.id)).map(|lesson| lesson.messages.as_slice()).collect()
        };
        if others.iter().any(|messages| !messages.is_empty()) {
            let title = if talk.lines.is_some() { "The lesson they are reading" } else { "The other lessons so far" };
            parts.push(format!("{title}:\n\n{}", prompt::history(&others)));
        }
        if state.planned(&talk.id).is_some() {
            parts.extend(prompt::questions(&state.saved.talks));
        }
        let earlier = talk.messages.split_last().map(|(_, earlier)| earlier).unwrap_or_default();
        if !earlier.is_empty() {
            parts.push(format!("This conversation so far:\n\n{}", prompt::history(&[earlier])));
            parts.extend(talk.lines.as_ref().map(|lines| prompt::about_lines(root, lines)));
        }
        parts.push(if state.is_ahead(&talk.id) { text.to_owned() } else { format!("The learner now says:\n\n{text}") });
        parts.join("\n\n---\n\n")
    }

    async fn session_for(self: &Arc<Self>, id: &str) -> Result<Ready> {
        let agent = self.current_agent().await?;
        let earlier = {
            let state = self.state();
            let talk = state.talk(id).ok_or(Error::NoConversation)?;
            let same_agent = talk.agent.as_ref() == Some(&agent.kind().id);
            let session = talk.session.clone().filter(|_| same_agent);
            session.map(|session| (state.is_open(&session, &agent), session))
        };
        match earlier {
            Some((true, session)) => return Ok(Ready { agent, session, fresh: false }),
            Some((false, session)) => {
                if let Some(reopened) = agent.reopen(&session).await {
                    self.prepare(&agent, reopened).await?;
                    return Ok(Ready { agent, session, fresh: false });
                }
            }
            None => {}
        }

        let lesson = self.state().lesson_to_fork(id, &agent);
        let forked = match &lesson {
            Some(lesson) => agent.fork(lesson).await.ok(), // A new session with the transcript also works.
            None => None,
        };
        let fresh = forked.is_none();
        let made = match forked {
            Some(forked) => forked,
            None => agent.create().await?,
        };
        let session = made.id.clone();
        self.prepare(&agent, made).await?;
        {
            let mut state = self.state();
            let lesson = state.talk(id).and_then(|talk| state.lesson_of(talk));
            let told = lesson.and_then(|lesson| lesson.background.clone()).filter(|_| !fresh);
            let untold = lesson.is_some_and(|lesson| lesson.untold) && !fresh;
            let talk = state.talk_mut(id).ok_or(Error::NoConversation)?;
            talk.session = Some(session.clone());
            talk.agent = Some(agent.kind().id.clone());
            talk.background = told;
            talk.untold = untold;
        }
        self.save().await?;
        Ok(Ready { agent, session, fresh })
    }

    async fn current_agent(self: &Arc<Self>) -> Result<Arc<Agent>> {
        let id = self.state().saved.agent.clone();
        self.agent(&id).await
    }

    async fn agent(self: &Arc<Self>, id: &str) -> Result<Arc<Agent>> {
        self.project.check_access().await?; // Agents only say that something is odd about their folder.
        let slot = Arc::clone(self.agents().entry(id.to_owned()).or_default());
        let mut slot = slot.lock().await;
        if self.state().closing {
            return Err(Error::Closed); // Nobody would stop it.
        }
        if let Some(agent) = &*slot
            && agent.is_running()
        {
            return Ok(Arc::clone(agent));
        }
        let kind = self.kinds.iter().find(|kind| kind.id == id).ok_or(Error::UnknownAgent)?;
        let change = self.project.change();
        let place = Workplace {
            root: self.project.root(),
            notes: change.is_none().then_some(&self.notes),
            protected: &change.map(Change::originals).unwrap_or_default(),
            search_path: &self.search_path,
        };
        // Weak, because the agent is owned by what it reports to.
        let listener: Weak<Self> = Arc::downgrade(self);
        let on_progress: OnProgress = Arc::new(move |session, progress| {
            if let Some(shared) = listener.upgrade() {
                shared.progress(session, progress);
            }
        });
        let agent = tokio::select! {
            started = Agent::start(kind, &place, on_progress) => Arc::new(started?),
            () = self.wait_for(|state| state.closing) => return Err(Error::Closed),
        };
        *slot = Some(Arc::clone(&agent));
        if self.state().closing {
            // Closing may have come before this one was there to stop.
            agent.stop().await;
            return Err(Error::Closed);
        }
        Ok(agent)
    }
}

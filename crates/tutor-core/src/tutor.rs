//! The conversations about one project: the lesson, and one for each question about some lines.
//!
//! The app keeps its own copy of what was said, so a conversation can move to another agent or
//! outlive its session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use agent_client_protocol::v1::schema::StopReason;
use serde::Serialize;
use tokio::sync::Mutex as AsyncMutex;
use ts_rs::TS;
use uuid::Uuid;

use crate::acp::{Agent, ModelSetting, OnProgress, Progress, Session, Workplace};
use crate::answer::Answer;
use crate::store::{SaveFile, Saved, Talk};
use crate::{AgentKind, Error, Lines, Message, Project, Result, SourceFile, Speaker, Store, background, prompt};

const LESSON: &str = "lesson";
const FIRST_MESSAGE: &str = "Teach me this project.";

/// Something the page should know about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum Event {
    /// A conversation has a new message, or an answer began or ended.
    Changed { talk: String },
    /// An answer is growing.
    Live { talk: String, text: String, doing: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Conversation {
    pub messages: Vec<Message>,
    /// The answer being written, if there is one.
    pub live: Option<Answering>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Answering {
    pub text: String,
    pub doing: String,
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
pub struct Choice {
    pub value: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Models {
    pub current: Option<String>,
    pub choices: Vec<Choice>,
}

/// What the page needs to show a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Overview {
    pub name: String,
    pub started: bool,
    pub background: String,
    pub agent: String,
    pub model: Option<String>,
    pub agents: Vec<Choice>,
    pub threads: Vec<Thread>,
}

/// What a tutor needs besides the project.
pub struct Settings {
    pub agents: Vec<AgentKind>,
    pub store: Store,
    /// The folder for course notes and the learner's background.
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

struct Shared {
    project: Project,
    kinds: Vec<AgentKind>,
    notes: PathBuf,
    search_path: String,
    on_event: Box<dyn Fn(Event) + Send + Sync>,
    /// Held while saving, so an older copy can't be written over a newer one.
    file: AsyncMutex<SaveFile>,
    /// Held while an agent starts, so it isn't started twice.
    agents: AsyncMutex<HashMap<String, Arc<Agent>>>,
    state: Mutex<State>,
}

/// Everything that changes while teaching. Decisions that depend on each other take the lock once.
struct State {
    saved: Saved,
    background: String,
    /// Answers being written, by conversation.
    turns: HashMap<String, Turn>,
    /// Sessions that are ready to use, by session id.
    open: HashMap<String, Arc<Agent>>,
    /// What each agent last offered, by agent id.
    models: HashMap<String, ModelSetting>,
}

struct Turn {
    answer: Answer,
    doing: &'static str,
    /// Known once the agent is ready.
    session: Option<String>,
    cancelled: bool,
}

/// A session that is ready for a prompt.
struct Ready {
    agent: Arc<Agent>,
    session: String,
    /// The agent has not seen this conversation yet.
    fresh: bool,
}

impl State {
    fn talk(&self, id: &str) -> Option<&Talk> {
        self.saved.talks.iter().find(|talk| talk.id == id)
    }

    fn talk_mut(&mut self, id: &str) -> Option<&mut Talk> {
        self.saved.talks.iter_mut().find(|talk| talk.id == id)
    }

    fn is_open(&self, session: &str, agent: &Arc<Agent>) -> bool {
        self.open.get(session).is_some_and(|owner| Arc::ptr_eq(owner, agent))
    }

    /// Adds the learner's message and marks the conversation as being answered.
    fn begin(&mut self, id: &str, shown: String) -> Result<()> {
        if self.turns.contains_key(id) {
            return Err(Error::StillAnswering);
        }
        let talk = self.talk_mut(id).ok_or(Error::NoConversation)?;
        talk.messages.push(Message { from: Speaker::You, text: shown });
        let turn = Turn { answer: Answer::default(), doing: "Starting", session: None, cancelled: false };
        self.turns.insert(id.to_owned(), turn);
        Ok(())
    }

    /// The lesson's session, if a new question can start from a copy of it.
    fn lesson_to_fork(&self, id: &str, agent: &Arc<Agent>) -> Option<String> {
        let asked = self.talk(id)?;
        let lesson = self.talk(LESSON)?;
        let session = lesson.session.clone()?;
        let can = asked.lines.is_some()
            && asked.messages.len() <= 1
            && agent.can_fork()
            && self.is_open(&session, agent)
            && !self.turns.contains_key(LESSON);
        can.then_some(session)
    }
}

impl Tutor {
    pub async fn open(project: Project, settings: Settings) -> Result<Self> {
        let Settings { agents: kinds, store, notes, search_path, on_event } = settings;
        let first = kinds.first().ok_or(Error::NoAgents)?;
        tokio::fs::create_dir_all(&notes).await.map_err(Error::io("make the folder for course notes"))?;
        // The sandbox and permission checks compare real paths.
        let notes = notes.canonicalize().map_err(Error::io("find the folder for course notes"))?;
        let background = background::read(&notes).await?;
        let (file, saved) = store.find(&project).await?;
        let mut saved = saved.unwrap_or_else(|| Saved {
            root: project.root().to_owned(),
            agent: first.id.clone(),
            models: Default::default(),
            talks: Vec::new(),
        });
        if !kinds.iter().any(|kind| kind.id == saved.agent) {
            saved.agent = first.id.clone();
        }
        let state = State { saved, background, turns: HashMap::new(), open: HashMap::new(), models: HashMap::new() };
        Ok(Self {
            shared: Arc::new(Shared {
                project,
                kinds,
                notes,
                search_path,
                on_event,
                file: AsyncMutex::new(file),
                agents: AsyncMutex::default(),
                state: Mutex::new(state),
            }),
        })
    }

    pub fn overview(&self) -> Overview {
        let state = self.shared.state();
        let agent = &state.saved.agent;
        let preset = || self.shared.kinds.iter().find(|kind| kind.id == *agent)?.model.clone();
        let threads = state
            .saved
            .talks
            .iter()
            .filter_map(|talk| Some(Thread { id: talk.id.clone(), lines: talk.lines.clone()? }));
        Overview {
            name: self.shared.project.name(),
            started: state.talk(LESSON).is_some(),
            background: state.background.clone(),
            agent: agent.clone(),
            model: state.saved.models.get(agent).cloned().or_else(preset),
            agents: self
                .shared
                .kinds
                .iter()
                .map(|kind| Choice { value: kind.id.clone(), name: kind.name.clone() })
                .collect(),
            threads: threads.collect(),
        }
    }

    pub async fn files(&self) -> Vec<String> {
        let project = self.shared.project.clone();
        let listing = tokio::task::spawn_blocking(move || project.files());
        listing.await.expect("listing files does not panic")
    }

    pub async fn read(&self, path: &str) -> Result<SourceFile> {
        self.shared.project.read(path).await
    }

    /// A conversation that hasn't started yet is empty.
    pub fn conversation(&self, id: &str) -> Conversation {
        let state = self.shared.state();
        let mut messages = state.talk(id).map(|talk| talk.messages.clone()).unwrap_or_default();
        let live = state.turns.get(id).map(|turn| Answering { text: turn.answer.text(), doing: turn.doing.to_owned() });
        if live.is_none() && messages.last().is_some_and(|last| last.from == Speaker::You) {
            let text = "*The app closed before this was answered. Ask again to continue.*".to_owned();
            messages.push(Message { from: Speaker::Tutor, text });
        }
        Conversation { messages, live }
    }

    /// Starts the course. Does nothing when it has already started.
    pub async fn start(&self) -> Result<()> {
        {
            let mut state = self.shared.state();
            if state.talk(LESSON).is_some() {
                return Ok(());
            }
            state.saved.talks.insert(0, Talk { id: LESSON.to_owned(), ..Talk::default() });
            state.begin(LESSON, FIRST_MESSAGE.to_owned())?;
        }
        self.answer(LESSON, FIRST_MESSAGE.to_owned()).await
    }

    pub async fn say(&self, id: &str, text: &str) -> Result<()> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::EmptyMessage);
        }
        let prompt = {
            let mut state = self.shared.state();
            state.begin(id, text.to_owned())?;
            let about_lines = state.talk(id).is_some_and(|talk| talk.lines.is_some());
            if about_lines { format!("{text}{}", prompt::SIDE_RULES) } else { text.to_owned() }
        };
        self.answer(id, prompt).await
    }

    /// Asks about some lines. Without a question, the lines are explained one by one.
    pub async fn explain(&self, path: &str, start: usize, end: usize, question: &str) -> Result<Thread> {
        let file = self.read(path).await?;
        let last = file.lines.len().max(1);
        let start = start.clamp(1, last);
        let end = end.clamp(start, last);
        let quote = file.lines.get(start - 1..end).unwrap_or_default().join("\n");
        let lines = Lines { path: file.path, start, end, quote };

        let question = question.trim();
        let (shown, asked) = match question {
            "" => ("Explain these lines", "Explain these lines."),
            _ => (question, question),
        };
        let about = prompt::about_lines(self.shared.project.root(), &lines);
        let text = format!("{asked}\n\n{about}{}", prompt::SIDE_RULES);
        let id = Uuid::new_v4().to_string();
        {
            let mut state = self.shared.state();
            state.saved.talks.push(Talk { id: id.clone(), lines: Some(lines.clone()), ..Talk::default() });
            state.begin(&id, shown.to_owned())?;
        }
        self.answer(&id, text).await?;
        Ok(Thread { id, lines })
    }

    /// Stops the answer being written, if there is one.
    pub fn stop(&self, id: &str) -> Result<()> {
        self.shared.cancel(id)
    }

    /// Removes a question about some lines.
    pub async fn remove(&self, id: &str) -> Result<()> {
        if id == LESSON {
            return Err(Error::LessonIsPermanent);
        }
        self.shared.cancel(id)?;
        self.shared.state().saved.talks.retain(|talk| talk.id != id);
        self.shared.save().await
    }

    pub async fn use_background(&self, text: &str) -> Result<String> {
        let background = background::write(&self.shared.notes, text).await?;
        self.shared.state().background.clone_from(&background);
        Ok(background)
    }

    pub async fn use_agent(&self, id: &str) -> Result<()> {
        if !self.shared.kinds.iter().any(|kind| kind.id == id) {
            return Err(Error::UnknownAgent);
        }
        {
            let mut state = self.shared.state();
            if !state.turns.is_empty() {
                return Err(Error::AgentBusy);
            }
            state.saved.agent = id.to_owned();
        }
        self.shared.save().await
    }

    /// The models the current agent offers. May have to start it.
    pub async fn models(&self) -> Result<Models> {
        Ok(self.shared.model_setting().await?.map(|(_, setting)| setting.models).unwrap_or_default())
    }

    pub async fn use_model(&self, model: &str) -> Result<()> {
        if !self.shared.state().turns.is_empty() {
            return Err(Error::AgentBusy);
        }
        let (agent, mut setting) = self.shared.model_setting().await?.ok_or(Error::NoModels)?;
        let sessions: Vec<String> = {
            let state = self.shared.state();
            let sessions = state.saved.talks.iter().filter_map(|talk| talk.session.clone());
            sessions.filter(|session| state.is_open(session, &agent)).collect()
        };
        for session in sessions {
            setting = agent.use_model(&session, &setting, model).await?;
        }
        setting.models.current = Some(model.to_owned());
        {
            let mut state = self.shared.state();
            let id = agent.kind().id.clone();
            state.saved.models.insert(id.clone(), model.to_owned());
            state.models.insert(id, setting);
        }
        self.shared.save().await
    }

    /// Stops every answer and agent, and saves.
    pub async fn close(&self) -> Result<()> {
        for turn in self.shared.state().turns.values_mut() {
            turn.cancelled = true;
        }
        let agents = std::mem::take(&mut *self.shared.agents.lock().await);
        for agent in agents.into_values() {
            agent.stop().await;
        }
        self.shared.save().await
    }

    /// Answers in the background. The page hears about it through events.
    async fn answer(&self, id: &str, text: String) -> Result<()> {
        if let Err(error) = self.shared.save().await {
            self.shared.state().turns.remove(id);
            return Err(error);
        }
        let (shared, id) = (Arc::clone(&self.shared), id.to_owned());
        tokio::spawn(async move { shared.run(&id, text).await });
        Ok(())
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("nothing panics while holding the state")
    }

    async fn save(&self) -> Result<()> {
        let file = self.file.lock().await;
        let saved = self.state().saved.clone();
        file.save(&saved).await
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
        let event = {
            let mut state = self.state();
            let turn = state.turns.iter_mut().find(|(_, turn)| turn.session.as_deref() == Some(session));
            let Some((id, turn)) = turn else { return };
            match progress {
                Progress::Text { message, text } => {
                    turn.answer.add(message, &text);
                    turn.doing = "Writing";
                }
                Progress::ToolCall { writes } => {
                    turn.answer.tool_ran();
                    turn.doing = if writes { "Saving notes" } else { "Reading the code" };
                }
            }
            Event::Live { talk: id.clone(), text: turn.answer.text(), doing: turn.doing.to_owned() }
        };
        (self.on_event)(event);
    }

    async fn run(self: Arc<Self>, id: &str, text: String) {
        (self.on_event)(Event::Changed { talk: id.to_owned() });
        let ended = self.ask(id, text).await;
        {
            let mut state = self.state();
            let Some(turn) = state.turns.remove(id) else { return };
            let said = turn.answer.text();
            let problem = match ended {
                _ if turn.cancelled => Some("*Stopped.*".to_owned()),
                Ok(StopReason::EndTurn) if !said.is_empty() => None,
                Ok(StopReason::EndTurn) => Some(
                    "**That didn't work.** The agent finished without an answer. Try again, or pick another model."
                        .into(),
                ),
                Ok(StopReason::Refusal) => Some("**That didn't work.** The agent declined to answer this.".into()),
                Ok(_) => Some("**That didn't work.** The answer was cut short.".into()),
                Err(error) => Some(format!("**That didn't work.** {error}.")),
            };
            let parts = [Some(said).filter(|said| !said.is_empty()), problem];
            let text = parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n");
            // The learner may have removed this conversation meanwhile.
            if let Some(talk) = state.talk_mut(id) {
                talk.messages.push(Message { from: Speaker::Tutor, text });
            }
        }
        if let Err(error) = self.save().await
            && let Some(talk) = self.state().talk_mut(id)
        {
            let text = format!("**This answer isn't saved.** {error}.");
            talk.messages.push(Message { from: Speaker::Tutor, text });
        }
        (self.on_event)(Event::Changed { talk: id.to_owned() });
    }

    async fn ask(self: &Arc<Self>, id: &str, text: String) -> Result<StopReason> {
        let Ready { agent, session, fresh } = self.session_for(id).await?;
        let (prompt, background) = {
            let mut state = self.state();
            let background = state.background.clone();
            let turn = state.turns.get_mut(id).ok_or(Error::NoConversation)?;
            if turn.cancelled {
                return Ok(StopReason::Cancelled);
            }
            turn.session = Some(session.clone());
            let talk = state.talk(id).ok_or(Error::NoConversation)?;
            let prompt = if fresh {
                self.introduction(talk, state.talk(LESSON), &background, &text)
            } else if talk.background.as_deref().unwrap_or_default() != background {
                format!("{}\n\n{text}", prompt::background_changed(&background))
            } else {
                text
            };
            (prompt, background)
        };
        let ended = agent.prompt(&session, prompt).await?;
        if let Some(talk) = self.state().talk_mut(id) {
            talk.background = Some(background);
        }
        Ok(ended)
    }

    /// The first prompt of a session, with everything the agent missed.
    fn introduction(&self, talk: &Talk, lesson: Option<&Talk>, background: &str, text: &str) -> String {
        let root = self.project.root();
        let notes_file = self.notes.join(format!("{}.md", self.project.name()));
        let mut parts = vec![prompt::instructions(root, &notes_file, background)];
        if let (Some(_), Some(lesson)) = (&talk.lines, lesson) {
            parts.push(format!("The lessons so far:\n\n{}", prompt::history(&lesson.messages)));
        }
        let earlier = talk.messages.split_last().map(|(_, earlier)| earlier).unwrap_or_default();
        if !earlier.is_empty() {
            parts.push(format!("This conversation so far:\n\n{}", prompt::history(earlier)));
            parts.extend(talk.lines.as_ref().map(|lines| prompt::about_lines(root, lines)));
        }
        parts.push(format!("The learner now says:\n\n{text}"));
        parts.join("\n\n---\n\n")
    }

    /// Finds or makes a session for a conversation.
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
            let told = state.talk(LESSON).and_then(|lesson| lesson.background.clone()).filter(|_| !fresh);
            let talk = state.talk_mut(id).ok_or(Error::NoConversation)?;
            talk.session = Some(session.clone());
            talk.agent = Some(agent.kind().id.clone());
            talk.background = told;
        }
        self.save().await?;
        Ok(Ready { agent, session, fresh })
    }

    /// The agent in use, started if needed.
    async fn current_agent(self: &Arc<Self>) -> Result<Arc<Agent>> {
        let id = self.state().saved.agent.clone();
        let mut agents = self.agents.lock().await;
        if let Some(agent) = agents.get(&id)
            && agent.is_running()
        {
            return Ok(Arc::clone(agent));
        }
        let kind = self.kinds.iter().find(|kind| kind.id == id).ok_or(Error::UnknownAgent)?;
        let place = Workplace { root: self.project.root(), notes: &self.notes, search_path: &self.search_path };
        // Weak, because the agent is owned by what it reports to.
        let listener: Weak<Self> = Arc::downgrade(self);
        let on_progress: OnProgress = Arc::new(move |session, progress| {
            if let Some(shared) = listener.upgrade() {
                shared.progress(session, progress);
            }
        });
        let agent = Arc::new(Agent::start(kind, &place, on_progress).await?);
        agents.insert(id, Arc::clone(&agent));
        Ok(agent)
    }

    /// Remembers a session as ready, with the learner's model.
    async fn prepare(&self, agent: &Arc<Agent>, session: Session) -> Result<()> {
        let kind = agent.kind();
        let wanted = self.state().saved.models.get(&kind.id).or(kind.model.as_ref()).cloned();
        let mut models = session.models;
        if let (Some(setting), Some(wanted)) = (&models, wanted) {
            let offered = setting.models.choices.iter().any(|choice| choice.value == wanted);
            if offered && setting.models.current.as_ref() != Some(&wanted) {
                models = Some(agent.use_model(&session.id, setting, &wanted).await?);
            }
        }
        let mut state = self.state();
        state.open.insert(session.id, Arc::clone(agent));
        if let Some(setting) = models {
            state.models.insert(kind.id.clone(), setting);
        }
        Ok(())
    }

    /// The current agent's model setting. Agents list their models only once a session exists.
    async fn model_setting(self: &Arc<Self>) -> Result<Option<(Arc<Agent>, ModelSetting)>> {
        let agent = self.current_agent().await?;
        if !self.state().models.contains_key(&agent.kind().id) {
            let session = agent.create().await?;
            self.prepare(&agent, session).await?;
        }
        let setting = self.state().models.get(&agent.kind().id).cloned();
        Ok(setting.map(|setting| (agent, setting)))
    }
}

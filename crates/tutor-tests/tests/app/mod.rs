use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;
use tutor_core::{
    AgentConfig, Changes, Event, FactCheck, Lesson, Lines, Progress, Project, Question, Search, Settings, Speaker,
    Store, Tutor, installed_agents,
};

/// A project, its saved state, and an app that has it open.
pub struct App {
    folder: TempDir,
    pub options: &'static str,
    pub tutor: Tutor,
    events: UnboundedReceiver<Event>,
}

async fn open(folder: &TempDir, options: &str) -> (Tutor, UnboundedReceiver<Event>) {
    let project = Project::open(&folder.path().join("shop")).unwrap();
    open_project(folder, options, project, Store::new(folder.path().join("state"))).await
}

async fn open_project(
    folder: &TempDir,
    options: &str,
    project: Project,
    store: Store,
) -> (Tutor, UnboundedReceiver<Event>) {
    let (sender, events) = unbounded_channel();
    let command = format!("{} {options}", env!("CARGO_BIN_EXE_scripted-agent"));
    let config = AgentConfig::read(&folder.path().join("state/agents.toml")).await.unwrap();
    let settings = Settings {
        // Without a PATH, only the scripted agent and what a test writes to the file are offered.
        agents: installed_agents("", Some(&command), &config),
        frontier: config.frontier,
        store,
        notes: folder.path().join("notes"),
        search_path: std::env::var("PATH").unwrap(),
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    (Tutor::open(project, settings).await.unwrap(), events)
}

impl App {
    pub async fn new(options: &'static str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("shop/src")).unwrap();
        fs::write(folder.path().join("shop/src/lib.rs"), "fn add(a: u8, b: u8) -> u8 {\n    a + b\n}\n").unwrap();
        let (tutor, events) = open(&folder, options).await;
        Self { folder, options, tutor, events }
    }

    /// A course of two written lessons, with an answer and a question about some lines in the first one. Also returns
    /// the id of the second lesson, which is open.
    pub async fn studied(options: &'static str) -> (Self, String) {
        let mut app = Self::new(options).await;
        app.start().await;
        app.settled().await;
        let lines =
            Lines { path: "src/lib.rs".into(), start: 2, end: 2, quote: "    a + b".into(), ..Lines::default() };
        let thread = app.tutor.explain(lines, &Question::Summary, Some("lesson")).await.unwrap();
        app.answer(&thread.id).await;
        app.say("lesson", "It overflows").await;
        let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
        (app, second)
    }

    pub async fn restart(&mut self) {
        self.tutor.close().await.unwrap();
        self.reopen().await;
    }

    /// Opens the project again after it was closed.
    pub async fn reopen(&mut self) {
        (self.tutor, self.events) = open(&self.folder, self.options).await;
    }

    /// Opens another folder beside the project.
    pub async fn reopen_at(&mut self, folder: &str) {
        let project = Project::open(&self.path(folder)).unwrap();
        (self.tutor, self.events) =
            open_project(&self.folder, self.options, project, Store::new(self.state_folder())).await;
    }

    /// Opens a frozen change in place of the project.
    pub async fn open_change(&mut self, id: &str) {
        self.tutor.close().await.unwrap();
        let (project, store) = self.changes().open(id).await.unwrap();
        (self.tutor, self.events) = open_project(&self.folder, self.options, project, store).await;
    }

    pub fn changes(&self) -> Changes {
        Changes::new(self.folder.path().join("state/changes"), std::env::var("PATH").unwrap())
    }

    pub fn path(&self, path: &str) -> PathBuf {
        dunce::canonicalize(self.folder.path()).unwrap().join(path)
    }

    pub async fn until(&mut self, what: &str, done: impl Fn(&Tutor) -> bool) {
        let waiting = async {
            while !done(&self.tutor) {
                self.events.recv().await.expect("the tutor is still open");
            }
        };
        timeout(Duration::from_secs(20), waiting).await.unwrap_or_else(|_| panic!("waited too long for {what}"));
    }

    /// Waits for the answer in a conversation and returns it.
    pub async fn answer(&mut self, talk: &str) -> String {
        self.until("an answer", |tutor| tutor.conversation(talk).live.is_none()).await;
        let last = self.tutor.conversation(talk).messages.pop().unwrap();
        assert_eq!(last.from, Speaker::Tutor);
        last.whole()
    }

    /// Waits until nothing is being written ahead of the learner.
    pub async fn settled(&mut self) {
        let busy = |tutor: &Tutor| {
            let overview = tutor.overview();
            let writing = |lesson: &Lesson| lesson.progress == Progress::Writing;
            let checking = |lesson: &Lesson| tutor.conversation(&lesson.id).check == Some(FactCheck::Running);
            let searching = overview.search == Search::Running;
            overview.planning || searching || overview.course.iter().any(|lesson| writing(lesson) || checking(lesson))
        };
        self.until("the next lesson", |tutor| !busy(tutor)).await;
    }

    pub fn progress(&self) -> Vec<Progress> {
        self.tutor.overview().course.iter().map(|lesson| lesson.progress).collect()
    }

    pub async fn say(&mut self, talk: &str, text: &str) -> String {
        self.tutor.say(talk, text).await.unwrap();
        self.answer(talk).await
    }

    pub async fn start(&mut self) -> String {
        self.tutor.start().await.unwrap();
        self.answer("lesson").await
    }

    /// Changes a file of the project, as a coding agent would.
    pub fn write(&self, path: &str, text: &str) {
        fs::write(self.folder.path().join("shop").join(path), text).unwrap();
    }

    /// Offers the scripted agent a second time, with `model`. Used from the next [`Self::restart`] on.
    pub fn add_agent(&self, id: &str, model: &str) {
        let command = env!("CARGO_BIN_EXE_scripted-agent");
        let entry = format!("[[agent]]\nid = '{id}'\ncommand = ['{command}']\nmodel = '{model}'\n");
        fs::write(self.state_folder().join("agents.toml"), entry).unwrap();
    }

    pub fn state_folder(&self) -> PathBuf {
        self.folder.path().join("state")
    }
}

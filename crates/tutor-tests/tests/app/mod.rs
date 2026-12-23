use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;
use tutor_core::{AgentConfig, Event, Progress, Project, Settings, Speaker, Store, Tutor, installed_agents};

/// A project, its saved state, and an app that has it open.
pub struct App {
    folder: TempDir,
    options: &'static str,
    pub tutor: Tutor,
    events: UnboundedReceiver<Event>,
}

async fn open(folder: &TempDir, options: &str) -> (Tutor, UnboundedReceiver<Event>) {
    let (sender, events) = unbounded_channel();
    let command = format!("{} {options}", env!("CARGO_BIN_EXE_scripted-agent"));
    let config = AgentConfig::read(&folder.path().join("state/agents.toml")).await.unwrap();
    let settings = Settings {
        // Without a PATH, only the scripted agent and what a test writes to the file are offered.
        agents: installed_agents("", Some(&command), &config),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path: std::env::var("PATH").unwrap(),
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let project = Project::open(&folder.path().join("shop")).unwrap();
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

    pub async fn restart(&mut self) {
        self.tutor.close().await.unwrap();
        (self.tutor, self.events) = open(&self.folder, self.options).await;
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
        last.text
    }

    /// Waits until nothing is being written ahead of the learner.
    pub async fn settled(&mut self) {
        let busy = |tutor: &Tutor| {
            let overview = tutor.overview();
            overview.planning || overview.course.iter().any(|lesson| lesson.progress == Progress::Writing)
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

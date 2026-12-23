use std::env;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, OnceCell};
use tutor_core::{AgentConfig, Error, Project, Result, Settings, Store, Tutor, installed_agents, shell_path};

/// The event that carries every [`tutor_core::Event`] to the page.
const EVENT: &str = "tutor";

/// What the app holds while it runs: the folders it uses, and the open project.
pub struct Desktop {
    pub store: Store,
    /// The learner's own choice of agents. The file may not exist.
    agents: PathBuf,
    notes: PathBuf,
    search_path: OnceCell<String>,
    open: Mutex<Opened>,
}

enum Opened {
    /// The page hasn't asked yet. Holds the folder given on the command line.
    Requested(PathBuf),
    Nothing,
    Project(Tutor),
}

/// A folder from the environment, so that tests stay away from the learner's own lessons.
fn folder(variable: &str, default: PathBuf) -> PathBuf {
    env::var_os(variable).map_or(default, PathBuf::from)
}

impl Desktop {
    pub fn new(home: PathBuf) -> Self {
        let requested = env::args_os().nth(1).map(PathBuf::from).filter(|path| path.is_dir());
        let state = folder("CODE_TUTOR_STATE", home.join(".code-tutor-app"));
        Self {
            agents: state.join("agents.toml"),
            store: Store::new(state),
            notes: folder("CODE_TUTOR_NOTES", home.join(".code-tutor")),
            search_path: OnceCell::new(),
            open: Mutex::new(requested.map_or(Opened::Nothing, Opened::Requested)),
        }
    }

    /// The open project. Opens the one from the command line the first time.
    pub async fn opened(&self, app: &AppHandle) -> Result<Option<Tutor>> {
        let mut open = self.open.lock().await;
        match std::mem::replace(&mut *open, Opened::Nothing) {
            Opened::Nothing => Ok(None),
            Opened::Requested(path) => {
                let tutor = self.tutor_for(app, &path).await?;
                *open = Opened::Project(tutor.clone());
                Ok(Some(tutor))
            }
            Opened::Project(tutor) => {
                *open = Opened::Project(tutor.clone());
                Ok(Some(tutor))
            }
        }
    }

    pub async fn tutor(&self, app: &AppHandle) -> Result<Tutor> {
        self.opened(app).await?.ok_or(Error::NoProject)
    }

    /// Opens a project in place of the current one, which stays open if this fails.
    pub async fn open(&self, app: &AppHandle, path: &Path) -> Result<()> {
        let mut open = self.open.lock().await;
        // Closed first, because it may be the same project, whose lessons must be saved before they are read.
        if let Opened::Project(tutor) = &*open {
            tutor.close().await?;
        }
        *open = Opened::Project(self.tutor_for(app, path).await?);
        Ok(())
    }

    pub async fn close(&self) {
        if let Opened::Project(tutor) = &*self.open.lock().await
            && let Err(error) = tutor.close().await
        {
            eprintln!("{error}"); // The window has gone, so there is nowhere else to say it.
        }
    }

    async fn tutor_for(&self, app: &AppHandle, path: &Path) -> Result<Tutor> {
        let search_path = self.search_path.get_or_init(shell_path).await;
        let custom = env::var("CODE_TUTOR_AGENT").ok();
        // Read for every project that is opened, so a change to the file doesn't need a restart.
        let config = AgentConfig::read(&self.agents).await?;
        let app = app.clone();
        let settings = Settings {
            agents: installed_agents(search_path, custom.as_deref(), &config),
            store: self.store.clone(),
            notes: self.notes.clone(),
            search_path: search_path.clone(),
            on_event: Box::new(move |event| {
                app.emit(EVENT, event).expect("events hold only text, and the page listens for them");
            }),
        };
        Tutor::open(Project::open(path)?, settings).await
    }
}

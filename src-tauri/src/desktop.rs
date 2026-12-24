use std::env;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, OnceCell};
use tutor_core::{
    AgentConfig, Changes, Error, Library, Project, Result, Settings, Store, Tutor, installed_agents, shell_path,
};

/// The event that carries every [`tutor_core::Event`] to the page.
const EVENT: &str = "tutor";

/// What the app holds while it runs: the folders it uses, and the open project.
pub struct Desktop {
    store: Store,
    /// Every course, for the page that lists them.
    pub library: Library,
    /// The learner's own choice of agents. The file may not exist.
    agents: PathBuf,
    notes: PathBuf,
    /// The folder with frozen changes and their lessons.
    changes: PathBuf,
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
        let notes = folder("CODE_TUTOR_NOTES", home.join(".code-tutor"));
        let store = Store::new(state.clone());
        Self {
            agents: state.join("agents.toml"),
            changes: state.join("changes"),
            library: Library::new(store.clone(), notes.clone()),
            store,
            notes,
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
                let tutor = self.tutor_for(app, Project::open(&path)?, self.store.clone()).await?;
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
        self.replace(app, Project::open(path)?, self.store.clone()).await
    }

    /// Closes the project and leaves nothing open.
    pub async fn leave(&self) -> Result<()> {
        let mut open = self.open.lock().await;
        if let Opened::Project(tutor) = &*open {
            tutor.close().await?;
        }
        *open = Opened::Nothing;
        Ok(())
    }

    /// Saves what the learner knows, and tells the open project if there is one.
    pub async fn use_background(&self, text: &str) -> Result<String> {
        match &*self.open.lock().await {
            Opened::Project(tutor) => tutor.use_background(text).await,
            Opened::Requested(_) | Opened::Nothing => self.library.use_background(text).await,
        }
    }

    /// Opens the lesson about a frozen change in place of the project.
    pub async fn open_change(&self, app: &AppHandle, id: &str) -> Result<()> {
        let (project, store) = self.changes().await.open(id).await?;
        self.replace(app, project, store).await
    }

    pub async fn changes(&self) -> Changes {
        Changes::new(self.changes.clone(), self.search_path().await.to_owned())
    }

    async fn search_path(&self) -> &str {
        self.search_path.get_or_init(shell_path).await
    }

    async fn replace(&self, app: &AppHandle, project: Project, store: Store) -> Result<()> {
        let mut open = self.open.lock().await;
        // Closed first, because it may be the same project, whose lessons must be saved before they are read.
        if let Opened::Project(tutor) = &*open {
            tutor.close().await?;
        }
        *open = Opened::Project(self.tutor_for(app, project, store).await?);
        Ok(())
    }

    pub async fn close(&self) {
        if let Opened::Project(tutor) = &*self.open.lock().await
            && let Err(error) = tutor.close().await
        {
            eprintln!("{error}"); // The window has gone, so there is nowhere else to say it.
        }
        if let Err(error) = self.library.forget_removed().await {
            eprintln!("{error}");
        }
    }

    async fn tutor_for(&self, app: &AppHandle, project: Project, store: Store) -> Result<Tutor> {
        // The project may have had a course that was just removed, and must start afresh.
        self.library.forget_removed().await?;
        let search_path = self.search_path().await;
        let custom = env::var("CODE_TUTOR_AGENT").ok();
        // Read for every project that is opened, so a change to the file doesn't need a restart.
        let config = AgentConfig::read(&self.agents).await?;
        let app = app.clone();
        let settings = Settings {
            agents: installed_agents(search_path, custom.as_deref(), &config),
            frontier: config.frontier,
            store,
            notes: self.notes.clone(),
            search_path: search_path.to_owned(),
            on_event: Box::new(move |event| {
                app.emit(EVENT, event).expect("events hold only text, and the page listens for them");
            }),
        };
        Tutor::open(project, settings).await
    }
}

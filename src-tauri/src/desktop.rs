use std::env;
use std::path::{Path, PathBuf};
use std::{fs, io};

use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::{Mutex, OnceCell};
use tutor_core::{
    AgentConfig, Changes, Course, Error, Language, Library, Profile, Project, Result, Settings, Store, Tutor,
    installed_agents, shell_path,
};

/// The event that carries every [`tutor_core::Event`] to the page.
const EVENT: &str = "tutor";

/// What the app holds while it runs: the folders it uses, and the open project.
pub struct Desktop {
    /// The folder for everything that the app keeps.
    state: PathBuf,
    store: Store,
    /// Every course. It changes only while `open` is locked, so that no project is opened or saved meanwhile.
    library: Library,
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
    Project(Tutor, Place),
}

/// A project, and where its lessons are saved.
#[derive(Clone)]
struct Place {
    project: Project,
    store: Store,
}

/// Everything that the app keeps, and the notes in it. Until version 0.6.0, these were two folders with other names.
/// Those stay untouched when another folder was chosen, as tests do.
fn folders(home: &Path, state: Option<PathBuf>, notes: Option<PathBuf>) -> (PathBuf, PathBuf) {
    // The notes have a folder of their own, because agents may write there, and `agents.toml` has commands that the app
    // runs.
    if let Some(state) = state {
        let notes = notes.unwrap_or_else(|| state.join("notes"));
        return (state, notes);
    }
    let state = moved(&home.join(".code-tutor-app"), home.join(".know-why"));
    let notes = notes.unwrap_or_else(|| moved(&home.join(".code-tutor"), state.join("notes")));
    (state, notes)
}

/// The folder at `new`, with what is still at `old`. When it can't be moved, the old one stays in use, so that nothing
/// is lost.
fn moved(old: &Path, new: PathBuf) -> PathBuf {
    match bring(old, &new) {
        Ok(()) => new,
        Err(error) => {
            eprintln!("Not everything in {} could be moved: {error}", old.display());
            if new.exists() { new } else { old.to_owned() }
        }
    }
}

/// Moves a file or folder. Where both are there, only what the new folder lacks.
fn bring(old: &Path, new: &Path) -> io::Result<()> {
    if !old.exists() {
        return Ok(());
    }
    if !new.exists() {
        new.parent().map_or(Ok(()), fs::create_dir_all)?;
        return fs::rename(old, new);
    }
    if !old.is_dir() || !new.is_dir() {
        return Ok(());
    }
    let mut result = Ok(());
    for entry in fs::read_dir(old)? {
        let entry = entry?;
        result = bring(&entry.path(), &new.join(entry.file_name())).and(result);
    }
    if fs::read_dir(old)?.next().is_none() {
        fs::remove_dir(old)?;
    }
    result
}

impl Desktop {
    pub fn new(home: PathBuf) -> Self {
        let requested = env::args_os().nth(1).map(PathBuf::from).filter(|path| path.is_dir());
        let chosen = |variable| env::var_os(variable).map(PathBuf::from);
        let (state, notes) = folders(&home, chosen("KNOW_WHY_STATE"), chosen("KNOW_WHY_NOTES"));
        let store = Store::new(state.clone());
        Self {
            agents: state.join("agents.toml"),
            changes: state.join("changes"),
            library: Library::new(store.clone(), notes.clone()),
            state,
            store,
            notes,
            search_path: OnceCell::new(),
            open: Mutex::new(requested.map_or(Opened::Nothing, Opened::Requested)),
        }
    }

    /// The open project. Opens the one from the command line the first time.
    pub async fn opened<R: Runtime>(&self, app: &AppHandle<R>) -> Result<Option<Tutor>> {
        let mut open = self.open.lock().await;
        match std::mem::replace(&mut *open, Opened::Nothing) {
            Opened::Nothing => Ok(None),
            Opened::Requested(path) => {
                let place = self.place(&path)?;
                let tutor = self.tutor_for(app, place.clone()).await?;
                *open = Opened::Project(tutor.clone(), place);
                Ok(Some(tutor))
            }
            Opened::Project(tutor, place) => {
                *open = Opened::Project(tutor.clone(), place);
                Ok(Some(tutor))
            }
        }
    }

    pub async fn tutor<R: Runtime>(&self, app: &AppHandle<R>) -> Result<Tutor> {
        self.opened(app).await?.ok_or(Error::NoProject)
    }

    /// Opens a project in place of the current one, which stays open if this fails.
    pub async fn open<R: Runtime>(&self, app: &AppHandle<R>, path: &Path) -> Result<()> {
        self.replace(app, self.place(path)?).await
    }

    pub async fn leave(&self) -> Result<()> {
        close(&mut *self.open.lock().await).await
    }

    pub async fn courses(&self) -> Result<Vec<Course>> {
        self.library.courses().await
    }

    /// Takes a course off the list, until a project is opened or the app closes. Then it is deleted.
    pub async fn remove_course(&self, root: &Path) -> Result<()> {
        let mut open = self.open.lock().await;
        close(&mut open).await?;
        self.library.remove(root).await
    }

    pub async fn bring_course_back(&self, root: &Path) -> Result<()> {
        let _open = self.open.lock().await;
        self.library.bring_back(root).await
    }

    pub async fn move_course<R: Runtime>(&self, app: &AppHandle<R>, from: &Path, to: &Path) -> Result<()> {
        let mut open = self.open.lock().await;
        close(&mut open).await?;
        let project = self.library.check_move(from, to).await?;
        // Before the course, because only this can be done again when the other fails.
        self.changes().await.move_project(from, project.root()).await?;
        self.library.move_course(from, to).await?;
        let place = self.place(to)?;
        *open = Opened::Project(self.tutor_for(app, place.clone()).await?, place);
        Ok(())
    }

    /// What the learner knows, also when no project is open.
    pub async fn profile(&self) -> Result<Profile> {
        self.library.profile().await
    }

    pub async fn use_profile(&self, profile: &Profile) -> Result<Profile> {
        match &*self.open.lock().await {
            Opened::Project(tutor, _) => tutor.use_profile(profile).await,
            Opened::Requested(_) | Opened::Nothing => self.library.use_profile(profile).await,
        }
    }

    /// The language of the app: the learner's choice, or else that of the computer. The browser isn't asked, because on
    /// macOS it only knows the languages that the app itself says it has.
    pub async fn language(&self) -> Language {
        if let Some(chosen) = Language::read(&self.state).await {
            return chosen;
        }
        let locale = env::var("KNOW_WHY_LANGUAGE").ok().or_else(sys_locale::get_locale);
        Language::for_locale(&locale.unwrap_or_default())
    }

    /// Uses another language from now on. A course that has begun stays in its own.
    pub async fn use_language(&self, language: Language) -> Result<()> {
        let open = self.open.lock().await;
        language.write(&self.state).await?;
        if let Opened::Project(tutor, _) = &*open {
            tutor.use_language(language);
        }
        Ok(())
    }

    pub async fn open_change<R: Runtime>(&self, app: &AppHandle<R>, id: &str) -> Result<()> {
        let (project, store) = self.changes().await.open(id).await?;
        self.replace(app, Place { project, store }).await
    }

    pub async fn changes(&self) -> Changes {
        Changes::new(self.changes.clone(), self.search_path().await.to_owned())
    }

    async fn search_path(&self) -> &str {
        self.search_path.get_or_init(shell_path).await
    }

    /// A folder with its lessons in the usual place.
    fn place(&self, path: &Path) -> Result<Place> {
        Ok(Place { project: Project::open(path)?, store: self.store.clone() })
    }

    async fn replace<R: Runtime>(&self, app: &AppHandle<R>, place: Place) -> Result<()> {
        let mut open = self.open.lock().await;
        let before = match &*open {
            Opened::Project(_, place) => Some(place.clone()),
            Opened::Requested(_) | Opened::Nothing => None,
        };
        // Closed first, because it may be the same project, whose lessons must be saved before they are read.
        close(&mut open).await?;
        let opened = self.tutor_for(app, place.clone()).await;
        let (tutor, place, result) = match (opened, before) {
            (Ok(tutor), _) => (tutor, place, Ok(())),
            // The page still shows this one. A closed tutor would take messages and never save them.
            (Err(error), Some(before)) => match self.tutor_for(app, before.clone()).await {
                Ok(tutor) => (tutor, before, Err(error)),
                Err(_) => return Err(error),
            },
            (Err(error), None) => return Err(error),
        };
        *open = Opened::Project(tutor, place);
        result
    }

    pub async fn close(&self) {
        let open = self.open.lock().await;
        if let Opened::Project(tutor, _) = &*open
            && let Err(error) = tutor.close().await
        {
            eprintln!("{error}"); // The window has gone, so there is nowhere else to say it.
        }
        if let Err(error) = self.library.forget_removed().await {
            eprintln!("{error}");
        }
    }

    async fn tutor_for<R: Runtime>(&self, app: &AppHandle<R>, Place { project, store }: Place) -> Result<Tutor> {
        let search_path = self.search_path().await;
        let custom = env::var("KNOW_WHY_AGENT").ok();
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
        let tutor = Tutor::open(project, settings).await?;
        tutor.use_language(self.language().await);
        // Only now, because a project that can't be opened must not end the chance to undo. When this project had the
        // course that was removed, it has a new one, and nobody has read the old notes yet.
        if let Err(error) = self.library.forget_removed().await {
            eprintln!("{error}"); // It is tried again next time, and is no reason to keep the learner from a project.
        }
        Ok(tutor)
    }
}

/// Closes the project, if there is one. When that fails, it stays open.
async fn close(open: &mut Opened) -> Result<()> {
    if let Opened::Project(tutor, _) = open {
        tutor.close().await?;
    }
    *open = Opened::Nothing;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tauri::test::{MockRuntime, mock_app};
    use tempfile::TempDir;
    use tutor_core::Aim;

    use super::*;

    /// The app in a temporary folder, with projects that have a course without lessons.
    async fn desktop(projects: &[&str]) -> (TempDir, Desktop, AppHandle<MockRuntime>) {
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join("state");
        fs::create_dir(&state).unwrap();
        // Its command never runs, but without any agent no project opens.
        fs::write(state.join("agents.toml"), "[[agent]]\nid = 'mine'\nname = 'Mine'\ncommand = ['mine']\n").unwrap();
        let store = Store::new(state.clone());
        let notes = folder.path().join("notes");
        let desktop = Desktop {
            agents: state.join("agents.toml"),
            changes: state.join("changes"),
            library: Library::new(store.clone(), notes.clone()),
            state,
            store,
            notes,
            search_path: OnceCell::new_with(Some(String::new())),
            open: Mutex::new(Opened::Nothing),
        };
        let app = mock_app().handle().clone();
        for name in projects {
            fs::create_dir(folder.path().join(name)).unwrap();
            desktop.open(&app, &folder.path().join(name)).await.unwrap();
        }
        desktop.leave().await.unwrap();
        (folder, desktop, app)
    }

    async fn names(desktop: &Desktop) -> Vec<String> {
        let mut names: Vec<_> = desktop.courses().await.unwrap().into_iter().map(|course| course.name).collect();
        names.sort();
        names
    }

    /// The folder as courses have it, without links.
    fn root(folder: &TempDir, name: &str) -> PathBuf {
        Project::open(&folder.path().join(name)).unwrap().root().to_owned()
    }

    fn damage(folder: &TempDir, name: &str) {
        for file in fs::read_dir(folder.path().join("state")).unwrap() {
            let path = file.unwrap().path();
            if path.file_name().unwrap().to_string_lossy().starts_with(&format!("{name}-")) {
                fs::write(path, "{").unwrap();
            }
        }
    }

    #[test]
    fn both_old_folders_become_one() {
        let home = tempfile::tempdir().unwrap();
        let path = |name: &str| home.path().join(name);
        let one = (path(".know-why"), path(".know-why/notes"));
        assert_eq!(folders(home.path(), None, None), one, "there is nothing to move");
        assert!(!path(".know-why").exists());

        for (folder, file) in [(".code-tutor-app", "agents.toml"), (".code-tutor", "background.txt")] {
            fs::create_dir(path(folder)).unwrap();
            fs::write(path(folder).join(file), "mine").unwrap();
        }
        for _ in 0..2 {
            assert_eq!(folders(home.path(), None, None), one);
            for file in [".know-why/agents.toml", ".know-why/notes/background.txt"] {
                assert_eq!(fs::read_to_string(path(file)).unwrap(), "mine");
            }
            assert!(!path(".code-tutor").exists() && !path(".code-tutor-app").exists());
        }
    }

    #[test]
    fn notes_without_lessons_move_too() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".code-tutor")).unwrap();
        fs::write(home.path().join(".code-tutor/background.txt"), "mine").unwrap();
        let (_, notes) = folders(home.path(), None, None);
        assert_eq!(fs::read_to_string(notes.join("background.txt")).unwrap(), "mine");
    }

    #[test]
    fn a_folder_that_is_already_there_gets_what_it_lacks() {
        let home = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| {
            let path = home.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(".know-why/agents.toml", "new");
        write(".know-why/changes/2/change.json", "new");
        write(".code-tutor-app/agents.toml", "old");
        write(".code-tutor-app/shop-1.v2.json", "old");
        write(".code-tutor-app/changes/1/change.json", "old");
        folders(home.path(), None, None);
        let read = |file: &str| fs::read_to_string(home.path().join(file)).unwrap();
        assert_eq!(read(".know-why/agents.toml"), "new");
        assert_eq!(read(".know-why/changes/2/change.json"), "new");
        assert_eq!(read(".know-why/shop-1.v2.json"), "old");
        assert_eq!(read(".know-why/changes/1/change.json"), "old");
        assert_eq!(read(".code-tutor-app/agents.toml"), "old", "what isn't used is kept");
    }

    #[test]
    fn another_folder_leaves_the_learners_own_alone() {
        let home = tempfile::tempdir().unwrap();
        for name in [".code-tutor-app", ".code-tutor"] {
            fs::create_dir(home.path().join(name)).unwrap();
        }
        let state = home.path().join("test");
        assert_eq!(folders(home.path(), Some(state.clone()), None), (state.clone(), state.join("notes")));
        assert!(home.path().join(".code-tutor-app").exists() && home.path().join(".code-tutor").exists());
    }

    #[cfg(unix)]
    #[test]
    fn folders_that_cannot_be_moved_stay_in_use() {
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir().unwrap();
        let old = [".code-tutor-app", ".code-tutor"].map(|name| home.path().join(name));
        for folder in &old {
            fs::create_dir(folder).unwrap();
        }
        let allow = |mode| fs::set_permissions(home.path(), fs::Permissions::from_mode(mode)).unwrap();
        allow(0o500);
        let (state, notes) = folders(home.path(), None, None);
        allow(0o700);
        assert_eq!([state, notes], old);
    }

    #[tokio::test]
    async fn the_open_project_goes_on_when_another_one_fails_to_open() {
        let (folder, desktop, app) = desktop(&["shop", "market"]).await;
        damage(&folder, "market");
        desktop.open(&app, &folder.path().join("shop")).await.unwrap();
        let failed = desktop.open(&app, &folder.path().join("market")).await;
        assert!(matches!(failed, Err(Error::BrokenSave { .. })));

        let tutor = desktop.tutor(&app).await.unwrap();
        assert_eq!(tutor.overview().name, "shop");
        tutor.use_aim(Aim { goal: "Still saved".to_owned(), ..Aim::default() }).await.unwrap();
        desktop.open(&app, &folder.path().join("shop")).await.unwrap();
        assert_eq!(desktop.tutor(&app).await.unwrap().overview().aim.goal, "Still saved");
    }

    #[tokio::test]
    async fn a_removed_course_can_come_back_after_a_project_failed_to_open() {
        let (folder, desktop, app) = desktop(&["shop", "market"]).await;
        damage(&folder, "market");
        desktop.remove_course(&root(&folder, "shop")).await.unwrap();
        desktop.open(&app, &folder.path().join("market")).await.unwrap_err();
        assert!(matches!(desktop.tutor(&app).await, Err(Error::NoProject)));
        desktop.bring_course_back(&root(&folder, "shop")).await.unwrap();
        assert_eq!(names(&desktop).await, ["shop"]);
    }

    #[tokio::test]
    async fn notes_that_cannot_be_read_keep_no_project_closed() {
        let (folder, desktop, app) = desktop(&["shop", "market"]).await;
        let shop = root(&folder, "shop");
        fs::create_dir_all(folder.path().join("notes/shop.md")).unwrap();
        desktop.remove_course(&shop).await.unwrap();
        desktop.open(&app, &shop).await.unwrap();
        desktop.leave().await.unwrap();
        assert!(matches!(desktop.bring_course_back(&shop).await, Err(Error::HasCourse(_))));
        assert_eq!(names(&desktop).await, ["market", "shop"]);
    }

    #[tokio::test]
    async fn courses_can_be_changed_at_the_same_time() {
        let (folder, desktop, app) = desktop(&["shop", "market", "till"]).await;
        let [shop, market, till] = ["shop", "market", "till"].map(|name| root(&folder, name));
        let moved = folder.path().join("moved");
        fs::rename(&till, &moved).unwrap();
        let (a, b, c) = tokio::join!(
            desktop.remove_course(&shop),
            desktop.move_course(&app, &till, &moved),
            desktop.remove_course(&market),
        );
        a.and(b).and(c).unwrap();
        assert_eq!(names(&desktop).await, ["moved"]);
        // Opening the moved course ended the chance to undo the first one. The second came after it.
        assert!(matches!(desktop.bring_course_back(&shop).await, Err(Error::NoCourse(_))));
        desktop.bring_course_back(&market).await.unwrap();
        assert_eq!(names(&desktop).await, ["market", "moved"]);
    }
}

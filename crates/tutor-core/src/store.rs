//! What is kept on disk: one file for each project, with everything that was said about it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

use crate::course::{FIRST_LESSON, Idea, Offer, Planned};
use crate::seen::Seen;
use crate::tutor::{Correction, Replaced};
use crate::{Aim, Error, Project, Result};

const EXTENSION: &str = ".v2.json";
/// Added to the name of a file whose course was removed, until nobody can want it back.
const REMOVED: &str = ".removed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Speaker {
    You,
    Tutor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Message {
    pub from: Speaker,
    pub text: String,
}

/// The lines a question is about, as they were when it was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Lines {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
    /// Whether `quote` is part of a diff, and the numbers count its lines and not those of the file.
    #[serde(default)]
    pub diff: bool,
    /// The nearest lines with words before them, the closest first. With these, the page finds the lines again after
    /// the file has changed. Empty in files from before the app kept them.
    #[serde(default)]
    pub before: Vec<String>,
    /// The same after them.
    #[serde(default)]
    pub after: Vec<String>,
    /// Whether another place in the file had the same lines, with much the same around them.
    #[serde(default)]
    pub twin: bool,
}

/// A conversation: a lesson, or a question about some lines.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Talk {
    pub id: String,
    /// The agent that holds `session`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// The lesson that was open when a question about some lines was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<String>,
    /// The course this session was last told about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Vec<String>>,
    /// What this session was last told the learner knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// What was wrong in a lesson. None when its facts weren't checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corrections: Option<Vec<Correction>>,
    /// The code that a lesson links to, as it was when the lesson was written or last checked. None in files from
    /// before the app kept it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Seen>,
    /// Whether the session still has to hear about the corrections.
    #[serde(default)]
    pub untold: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub root: PathBuf,
    pub agent: String,
    /// The model picked for each agent.
    #[serde(default)]
    pub models: std::collections::BTreeMap<String, String>,
    /// The thinking level picked for each agent.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub thinking: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub course: Vec<Planned>,
    /// Lessons that aren't in the course, but could be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Offer>,
    /// Ideas that the project relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ideas: Vec<Idea>,
    /// Whether the agent has chosen the lessons after the first one. None in files from before this was saved.
    #[serde(default)]
    pub planned: Option<bool>,
    /// The same in files from before they could be added. [`Saved::upgrade`] empties it.
    #[serde(default, skip_serializing)]
    left_out: Vec<String>,
    /// The lesson that was opened last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<String>,
    /// What the learner wants from this project.
    #[serde(default)]
    pub aim: Aim,
    pub talks: Vec<Talk>,
    /// What comes back when the lesson being written again doesn't work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced: Option<Replaced>,
}

impl Saved {
    /// A project that nothing was said about yet.
    pub(crate) fn new(root: &Path, agent: &str) -> Self {
        Self {
            root: root.to_owned(),
            agent: agent.to_owned(),
            models: Default::default(),
            thinking: Default::default(),
            course: Vec::new(),
            offers: Vec::new(),
            ideas: Vec::new(),
            planned: Some(false),
            left_out: Vec::new(),
            reading: None,
            aim: Aim::default(),
            talks: Vec::new(),
            replaced: None,
        }
    }

    /// Brings what an older version saved up to date.
    fn upgrade(&mut self) {
        self.offers.extend(self.left_out.drain(..).map(|part| part.as_str().into()));
        if let Some(replaced) = &mut self.replaced {
            replaced.upgrade();
        }
        let planned = self.course.len() > 1 || !self.offers.is_empty();
        self.planned.get_or_insert(planned);
    }
}

/// The folder with a file for each project.
#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

/// Where one project is saved.
#[derive(Debug)]
pub(crate) struct SaveFile {
    path: PathBuf,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Finds the project's file by the path inside it, so the file's own name doesn't matter.
    pub(crate) async fn find(&self, project: &Project) -> Result<(SaveFile, Option<Saved>)> {
        let own_name = format!("{}-", project.name());
        for file in self.files().await? {
            match file.load().await {
                Ok(saved) if saved.root == project.root() => return Ok((file, Some(saved))),
                Ok(_) => {}
                // Starting afresh would hide lessons that a person could still repair.
                Err(error) if file.name().starts_with(&own_name) => return Err(error),
                Err(_) => {}
            }
        }
        let path = self.folder.join(format!("{own_name}{}{EXTENSION}", Uuid::new_v4().simple()));
        Ok((SaveFile { path }, None))
    }

    /// The file of every course.
    pub(crate) async fn files(&self) -> Result<Vec<SaveFile>> {
        self.files_ending(EXTENSION).await
    }

    /// The files that were set aside.
    pub(crate) async fn set_aside(&self) -> Result<Vec<SaveFile>> {
        self.files_ending(&format!("{EXTENSION}{REMOVED}")).await
    }

    async fn files_ending(&self, end: &str) -> Result<Vec<SaveFile>> {
        let action = "look for saved lessons";
        let mut entries = match tokio::fs::read_dir(&self.folder).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::io(action)(error)),
        };
        let mut files = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(Error::io(action))? {
            let file = SaveFile { path: entry.path() };
            if file.name().ends_with(end) {
                files.push(file);
            }
        }
        Ok(files)
    }
}

impl SaveFile {
    fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub(crate) async fn modified(&self) -> Result<SystemTime> {
        let info = tokio::fs::metadata(&self.path).await;
        info.and_then(|info| info.modified()).map_err(Error::io("read your saved lessons"))
    }

    pub(crate) async fn set_aside(self) -> Result<()> {
        let aside = self.path.with_file_name(format!("{}{REMOVED}", self.name()));
        tokio::fs::rename(&self.path, aside).await.map_err(Error::io("remove the course"))
    }

    pub(crate) async fn bring_back(self) -> Result<()> {
        let name = self.name();
        let back = self.path.with_file_name(name.strip_suffix(REMOVED).unwrap_or(&name));
        tokio::fs::rename(&self.path, back).await.map_err(Error::io("bring the course back"))
    }

    pub(crate) async fn delete(self) -> Result<()> {
        tokio::fs::remove_file(&self.path).await.map_err(Error::io("remove the course"))
    }

    pub(crate) async fn load(&self) -> Result<Saved> {
        let bytes = tokio::fs::read(&self.path).await.map_err(Error::io("read your saved lessons"))?;
        let mut saved: Saved = serde_json::from_slice(&bytes)
            .map_err(|source| Error::BrokenSave { path: self.path.display().to_string(), source })?;
        // Before the app knew about lessons, they were all in one conversation.
        if saved.course.is_empty() && saved.talks.iter().any(|talk| talk.id == FIRST_LESSON) {
            saved.course.push(Planned::new(FIRST_LESSON, "Earlier lessons"));
        }
        saved.upgrade();
        Ok(saved)
    }

    /// Writes beside the file and then renames, so a crash can't leave half a file.
    pub(crate) async fn save(&self, saved: &Saved) -> Result<()> {
        let action = "save your lessons";
        let json = serde_json::to_vec_pretty(saved).expect("saved lessons hold only strings and numbers");
        let beside = self.path.with_extension("json.new");
        tokio::fs::create_dir_all(self.path.parent().unwrap_or(Path::new("."))).await.map_err(Error::io(action))?;
        tokio::fs::write(&beside, json).await.map_err(Error::io(action))?;
        tokio::fs::rename(&beside, &self.path).await.map_err(Error::io(action))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn finds_a_project_by_its_path_and_not_its_name() {
        let base = tempfile::tempdir().unwrap();
        let store = Store::new(base.path().join("state"));
        let mut projects = Vec::new();
        for parent in ["one", "two"] {
            let root = base.path().join(parent).join("shop");
            fs::create_dir_all(&root).unwrap();
            projects.push(Project::open(&root).unwrap());
        }
        let (file, saved) = store.find(&projects[0]).await.unwrap();
        assert!(saved.is_none());
        let root = projects[0].root().to_owned();
        let (models, thinking) = Default::default();
        file.save(&Saved {
            root,
            agent: "pi".into(),
            models,
            thinking,
            offers: Vec::new(),
            ideas: Vec::new(),
            planned: Some(false),
            left_out: vec!["The README. It is short.".to_owned()],
            course: vec![],
            reading: None,
            aim: Aim::default(),
            talks: vec![],
            replaced: None,
        })
        .await
        .unwrap();

        assert_eq!(store.find(&projects[0]).await.unwrap().1.unwrap().agent, "pi");
        assert!(store.find(&projects[1]).await.unwrap().1.is_none());
    }

    #[tokio::test]
    async fn reads_lessons_saved_by_the_first_app_and_reports_a_broken_file() {
        let base = tempfile::tempdir().unwrap();
        let project = Project::open(base.path()).unwrap();
        let state = base.path().join("state");
        fs::create_dir(&state).unwrap();
        let file = state.join(format!("{}-1k21p.v2.json", project.name()));
        let json = serde_json::json!({
            "root": project.root(), "agent": "opencode", "models": {},
            "talks": [{ "id": "lesson", "agent": "opencode", "session": "s", "messages": [{ "from": "you", "text": "Hi" }] }],
        });
        fs::write(&file, json.to_string()).unwrap();
        let store = Store::new(state);
        let saved = store.find(&project).await.unwrap().1.unwrap();
        assert_eq!(saved.talks[0].messages[0], Message { from: Speaker::You, text: "Hi".into() });
        assert_eq!(saved.course, [Planned::new(FIRST_LESSON, "Earlier lessons")]);

        fs::write(&file, "{").unwrap();
        assert!(matches!(store.find(&project).await, Err(Error::BrokenSave { .. })));
    }
}

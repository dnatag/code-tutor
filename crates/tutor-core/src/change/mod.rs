//! Work that a coding agent did, frozen so that it can be taught while the original goes on changing.
//!
//! [`Changes`] is the way in. It finds unfinished work in a repository, and copies one change into the app's own
//! folder. The copy opens like any other [`Project`], whose files come with their old lines.

mod find;
mod freeze;
mod git;

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use ts_rs::TS;
use uuid::Uuid;

use self::find::Repository;
pub use self::find::{FoundChange, Source};
use crate::project::with_slashes;
use crate::{Error, Project, Result, Store};

/// The folder in a frozen copy with the old files, the diffs and a summary, for the agent.
pub(crate) const DETAILS: &str = ".code-tutor";
const RECORD: &str = "change.json";
/// How long finding the smallest difference between two versions of a file may take. After that it may be larger.
const DIFF_LIMIT: Duration = Duration::from_secs(2);

/// What happened to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum FileChange {
    Added,
    Changed,
    Removed,
}

/// A file in a frozen change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChangedFile {
    pub path: String,
    /// Its earlier path, when it was moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<String>,
    pub change: FileChange,
    pub added_lines: usize,
    pub removed_lines: usize,
    /// Why it isn't worth a lesson, such as a lock file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_aside: Option<String>,
}

/// A file that isn't in the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LeftOut {
    pub path: String,
    pub reason: String,
}

/// Everything that is known about a frozen change. It is saved beside the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Change {
    pub id: String,
    /// The folder that was open when it was made.
    pub project: PathBuf,
    /// The repository's own folder, which all its worktrees share.
    pub repository: PathBuf,
    /// The folders of all its worktrees at that time, because agents may be working in them.
    pub worktrees: Vec<PathBuf>,
    pub source: Source,
    pub name: String,
    pub base: Option<String>,
    pub commits: usize,
    pub uncommitted_files: usize,
    /// When the copy was made, in seconds since 1970.
    pub taken_at: u64,
    /// The state of the original, to notice when it has moved on.
    pub state: String,
    /// Whether files were still changing after several attempts to copy them.
    pub unsettled: bool,
    pub files: Vec<ChangedFile>,
    pub left_out: Vec<LeftOut>,
}

/// A lesson about a change, for the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChangeLesson {
    pub id: String,
    /// What the lesson is about, or the name of the change until the agent has said it.
    pub title: String,
    pub name: String,
    #[ts(type = "number")]
    pub taken_at: u64,
}

/// What the learner can choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChangeList {
    pub found: Vec<FoundChange>,
    /// Branches that a change can be compared with instead.
    pub bases: Vec<String>,
    /// Lessons that were made before, the newest first.
    pub lessons: Vec<ChangeLesson>,
}

/// A line of a file in both versions. It has no old number when it was added, and no new one when it was removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Numbers {
    pub old: Option<usize>,
    pub new: Option<usize>,
}

impl Change {
    fn file(&self, path: &str) -> Option<&ChangedFile> {
        self.files.iter().find(|file| file.path == path)
    }

    /// The folders the agent must not touch, whatever the system would allow by default.
    pub fn originals(&self) -> Vec<PathBuf> {
        [&self.project, &self.repository].into_iter().chain(&self.worktrees).cloned().collect()
    }
}

/// The text of a file, with `\n` after every line. On Windows, Git may write `\r\n` where an agent wrote `\n`, and then
/// every line would look changed.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// Both versions of a file as one text, with the numbers of each line.
pub(crate) fn compare(old: &str, new: &str) -> (Vec<String>, Vec<Numbers>) {
    let diff = TextDiff::configure().timeout(DIFF_LIMIT).diff_lines(old, new);
    let changes = diff.iter_all_changes().map(|change| {
        let text = change.value().trim_end_matches(['\n', '\r']).to_owned();
        let numbers = Numbers { old: change.old_index().map(|at| at + 1), new: change.new_index().map(|at| at + 1) };
        (text, numbers)
    });
    changes.unzip()
}

/// How many lines were added and removed, and the difference as `diff -u` shows it.
fn unified(old: &str, new: &str, path: &str) -> (usize, usize, String) {
    let diff = TextDiff::configure().timeout(DIFF_LIMIT).diff_lines(old, new);
    let count = |tag| diff.iter_all_changes().filter(|change| change.tag() == tag).count();
    let text = diff.unified_diff().context_radius(12).header(&format!("a/{path}"), &format!("b/{path}")).to_string();
    (count(ChangeTag::Insert), count(ChangeTag::Delete), text)
}

impl Project {
    /// Both versions of a file that a frozen change touched, or None for any other file.
    pub(crate) async fn both_versions(&self, path: &str) -> Result<Option<(String, String, String)>> {
        let Some(change) = self.change() else { return Ok(None) };
        let path = self.path_in_change(path);
        let Some(file) = change.file(&path).filter(|file| file.set_aside.is_none()) else { return Ok(None) };
        let old = self.root().join(DETAILS).join("old").join(file.moved_from.as_ref().unwrap_or(&file.path));
        let read = async |file: &Path| match tokio::fs::read(file).await {
            Ok(bytes) => Ok(text_of(&bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(Error::io(format!("read {path}"))(error)),
        };
        let old = if file.change == FileChange::Added { String::new() } else { read(&old).await? };
        let new =
            if file.change == FileChange::Removed { String::new() } else { read(&self.root().join(&path)).await? };
        Ok(Some((path, old, new)))
    }

    /// Whether a link such as `src/a.rs:12` leads to a line that exists, in the old version for a removed file.
    pub(crate) fn has_code(&self, link: &str) -> bool {
        let (path, line) = link.rsplit_once(':').or_else(|| link.rsplit_once("#L")).unwrap_or((link, "1"));
        let Ok(line) = line.split('-').next().unwrap_or(line).parse::<usize>() else { return false };
        let path = self.path_in_change(path);
        let changed = self.change().and_then(|change| change.file(&path));
        let file = match changed {
            Some(file) if file.change == FileChange::Removed => self.root().join(DETAILS).join("old").join(&path),
            _ => match self.locate(&path) {
                Ok(file) => file,
                Err(_) => return false,
            },
        };
        std::fs::read(file).is_ok_and(|text| (1..=String::from_utf8_lossy(&text).lines().count()).contains(&line))
    }

    /// The path of a project file, also for a link to its diff or its old version, which agents sometimes make.
    pub(crate) fn path_in_change(&self, path: &str) -> String {
        let path = path.replace('\\', "/");
        let root = format!("{}/", with_slashes(self.root()));
        let path = path.strip_prefix(&root).unwrap_or(&path);
        let details = path.strip_prefix(DETAILS).and_then(|rest| rest.strip_prefix('/'));
        let old = details.and_then(|rest| rest.strip_prefix("old/"));
        let diff = details.and_then(|rest| rest.strip_prefix("diff/")?.strip_suffix(".diff"));
        old.or(diff).unwrap_or(path).to_owned()
    }
}

/// The frozen changes in the app's folder, and the repositories they come from.
#[derive(Debug, Clone)]
pub struct Changes {
    folder: PathBuf,
    search_path: String,
}

impl Changes {
    /// `folder` is where the copies are kept, and `search_path` the PATH with Git.
    pub fn new(folder: PathBuf, search_path: String) -> Self {
        Self { folder, search_path }
    }

    /// Unfinished work in the repository that `project` is part of.
    pub async fn list(&self, project: &Path) -> Result<ChangeList> {
        let project = dunce::canonicalize(project).map_err(|_| Error::NoFolder(project.display().to_string()))?;
        let repository = Repository::open(&project, &self.search_path).await?;
        let home = freeze::home_of(&repository).await?;
        let (found, bases, lessons) =
            tokio::try_join!(repository.changes(&project), repository.branches(), self.lessons(&home))?;
        Ok(ChangeList { found, bases, lessons })
    }

    /// Copies a change, and returns the id of the copy. When the same state was copied before, it returns that one.
    pub async fn freeze(&self, project: &Path, source: &Source, base: Option<&str>) -> Result<String> {
        let project = dunce::canonicalize(project).map_err(|_| Error::NoFolder(project.display().to_string()))?;
        let repository = Repository::open(&project, &self.search_path).await?;
        let plan = freeze::Plan::new(&repository, &project, source, base).await?;
        for change in self.records().await? {
            if plan.is_same_as(&change) {
                return Ok(change.id);
            }
        }
        let id = Uuid::new_v4().simple().to_string();
        // Under another name until it is complete, so that a crash can't leave half a change in the list.
        let unfinished = self.folder.join(format!("{id}.part"));
        let made = plan.copy(id.clone(), &unfinished).await;
        let finished = match made {
            Ok(()) => tokio::fs::rename(&unfinished, self.folder.join(&id)).await.map_err(Error::io("keep the copy")),
            Err(error) => Err(error),
        };
        if finished.is_err() {
            tokio::fs::remove_dir_all(&unfinished).await.ok(); // The first problem is the one to report.
        }
        finished.map(|()| id)
    }

    /// Opens a frozen change as a project, with the store for its lesson.
    pub async fn open(&self, id: &str) -> Result<(Project, Store)> {
        let folder = self.folder_of(id)?;
        let change = read_record(&folder).await?;
        let project = Project::frozen(&folder.join("copy"), change)?;
        Ok((project, Store::new(folder)))
    }

    /// Whether the original is still as it was when it was copied.
    pub async fn is_current(&self, project: &Project) -> Result<bool> {
        let Some(change) = project.change() else { return Ok(true) };
        freeze::is_current(change, &self.search_path).await
    }

    /// Deletes a lesson about a change with its copy.
    pub async fn delete(&self, id: &str) -> Result<()> {
        tokio::fs::remove_dir_all(self.folder_of(id)?).await.map_err(Error::io("delete the lesson"))
    }

    /// The id comes from the page, so it must not lead to another folder.
    fn folder_of(&self, id: &str) -> Result<PathBuf> {
        let id = Uuid::try_parse(id).map_err(|_| Error::NoChange)?;
        Ok(self.folder.join(id.simple().to_string()))
    }

    async fn records(&self) -> Result<Vec<Change>> {
        let action = "look for lessons about changes";
        let mut entries = match tokio::fs::read_dir(&self.folder).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Error::io(action)(error)),
        };
        let mut records = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(Error::io(action))? {
            // One broken lesson must not hide the others.
            if Path::new(&entry.file_name()).extension().is_none()
                && let Ok(change) = read_record(&entry.path()).await
            {
                records.push(change);
            }
        }
        Ok(records)
    }

    async fn lessons(&self, repository: &Path) -> Result<Vec<ChangeLesson>> {
        let mut lessons = Vec::new();
        for change in self.records().await?.into_iter().filter(|change| change.repository == repository) {
            let Ok((project, store)) = self.open(&change.id).await else { continue };
            let title =
                store.find(&project).await.ok().and_then(|(_, saved)| Some(saved?.course.first()?.title.clone()));
            let title = title.filter(|title| !title.is_empty()).unwrap_or_else(|| change.name.clone());
            lessons.push(ChangeLesson { id: change.id, title, name: change.name, taken_at: change.taken_at });
        }
        lessons.sort_by_key(|lesson| std::cmp::Reverse(lesson.taken_at));
        Ok(lessons)
    }
}

async fn read_record(folder: &Path) -> Result<Change> {
    let bytes = tokio::fs::read(folder.join(RECORD)).await.map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::NoChange,
        _ => Error::io("read the saved change")(error),
    })?;
    let broken = |source| Error::BrokenSave { path: folder.join(RECORD).display().to_string(), source };
    serde_json::from_slice(&bytes).map_err(broken)
}

/// What the learner is told about a file in the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FileInChange {
    pub path: String,
    pub moved_from: Option<String>,
    pub change: FileChange,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub set_aside: Option<String>,
    /// Whether the lesson links to it.
    pub in_lesson: bool,
}

/// The change that is open, for the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChangeInfo {
    pub id: String,
    /// The folder to go back to.
    pub project: String,
    pub source: Source,
    pub name: String,
    pub base: Option<String>,
    pub commits: usize,
    pub uncommitted_files: usize,
    #[ts(type = "number")]
    pub taken_at: u64,
    pub unsettled: bool,
    pub files: Vec<FileInChange>,
    pub left_out: Vec<LeftOut>,
}

impl ChangeInfo {
    /// `said` is everything the tutor said in the lesson.
    pub(crate) fn new(change: &Change, said: &str) -> Self {
        let linked = linked_paths(said);
        let files = change.files.iter().map(|file| FileInChange {
            path: file.path.clone(),
            moved_from: file.moved_from.clone(),
            change: file.change,
            added_lines: file.added_lines,
            removed_lines: file.removed_lines,
            set_aside: file.set_aside.clone(),
            in_lesson: linked.iter().any(|link| leads_to(link, &file.path)),
        });
        Self {
            id: change.id.clone(),
            project: change.project.to_string_lossy().into_owned(),
            source: change.source.clone(),
            name: change.name.clone(),
            base: change.base.clone(),
            commits: change.commits,
            uncommitted_files: change.uncommitted_files,
            taken_at: change.taken_at,
            unsettled: change.unsettled,
            files: files.collect(),
            left_out: change.left_out.clone(),
        }
    }
}

/// The targets of Markdown links and of the boxes in diagrams, without line numbers.
fn linked_paths(text: &str) -> Vec<&str> {
    let links = text.split("](").skip(1).filter_map(|rest| rest.split(')').next());
    let clicks = text.lines().filter_map(|line| line.trim().strip_prefix("click ")?.split('"').nth(1));
    let without_line = |target: &'_ str| -> usize {
        let end = target.rfind(['/', '\\']).map_or(0, |slash| slash + 1);
        target[end..].find([':', '#']).map_or(target.len(), |at| end + at)
    };
    links.chain(clicks).map(|target| &target[..without_line(target)]).collect()
}

fn leads_to(link: &str, path: &str) -> bool {
    let link = link.strip_suffix(".diff").unwrap_or(link);
    link.strip_suffix(path).is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// The numbers of files by what happened to them, for the summary.
fn counts(files: &[ChangedFile]) -> HashMap<&'static str, usize> {
    let mut counts = HashMap::new();
    for file in files {
        let kind = match file.change {
            FileChange::Added => "added",
            FileChange::Changed => "changed",
            FileChange::Removed => "removed",
        };
        *counts.entry(kind).or_default() += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_versions_become_one_text() {
        let (lines, numbers) = compare("a\nb\nc\n", "a\nB\nc\nd\n");
        assert_eq!(lines, ["a", "b", "B", "c", "d"]);
        let pairs: Vec<_> = numbers.iter().map(|line| (line.old, line.new)).collect();
        let expected = [(Some(1), Some(1)), (Some(2), None), (None, Some(2)), (Some(3), Some(3)), (None, Some(4))];
        assert_eq!(pairs, expected);
    }

    #[test]
    fn a_change_at_the_end_without_a_newline_keeps_its_lines_apart() {
        assert_eq!(compare("a\nb", "a\nb\nc").0.last().unwrap(), "c");
    }

    #[test]
    fn knows_which_files_a_lesson_links_to() {
        let text = "See [a](/copy/src/a.rs:12) and [b](src/b.rs#L3).\n```mermaid\nclick x \"/copy/c.rs:1\"\n```";
        let linked = linked_paths(text);
        let has = |path: &str| linked.iter().any(|link| leads_to(link, path));
        assert!(has("src/a.rs") && has("src/b.rs") && has("c.rs"));
        assert!(!has("rc/a.rs") && !has("d.rs"));
    }
}

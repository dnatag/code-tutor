//! Work that a coding agent did, frozen so that it can be taught while the original goes on changing.
//!
//! [`Changes`] is the way in. It finds unfinished work in a repository, and copies one change into the app's own
//! folder. The copy opens like any other [`Project`], whose files come with their old lines.

mod find;
mod freeze;
mod git;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use ts_rs::TS;
use uuid::Uuid;

use self::find::Repository;
pub use self::find::{FoundChange, Source};
use crate::error::{Action, phrases};
use crate::project::with_slashes;
use crate::{Error, Project, Reading, Result, Store};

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
    pub set_aside: Option<Reason>,
}

phrases! {
    /// Why a file isn't in the copy, or isn't worth a lesson. Saved with the change, so a phrase can't be altered.
    pub enum Reason {
        Outside = "a link that leads out of the project",
        Repository = "another repository",
        OwnName = "code-tutor uses this name itself",
        BadName = "its name isn't valid text",
        TooLarge = "too large",
        Secret = "may hold a password or key",
        NotAFile = "not a file",
        LineEndings = "only line endings",
        LockFile = "lock file",
        Generated = "generated",
        NotText = "not text",
    }
}

/// A file that isn't in the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LeftOut {
    pub path: String,
    pub reason: Reason,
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
        let old = format!("{DETAILS}/old/{}", file.moved_from.as_ref().unwrap_or(&file.path));
        let read = async |file: &str| match self.locate(file) {
            // The learner doesn't know where the old version is kept.
            Ok(found) => Ok(text_of(&tokio::fs::read(found).await.map_err(Error::unreadable(path.as_str()))?)),
            Err(Error::NoFile(_)) => Ok(String::new()), // Such as an old link, which isn't saved.
            Err(error) => Err(error),
        };
        let old = if file.change == FileChange::Added { String::new() } else { read(&old).await? };
        let new = if file.change == FileChange::Removed { String::new() } else { read(&path).await? };
        Ok(Some((path, old, new)))
    }

    /// Whether a link such as `src/a.rs:12` leads to a line that exists, in the old version for a removed file.
    pub(crate) fn has_code(&self, link: &str) -> bool {
        let (path, line) = split_link(link);
        let Ok(line) = line.unwrap_or("1").parse::<usize>() else { return false };
        let Ok(file) = self.locate_in_change(&decoded(path)) else { return false };
        std::fs::read(file).is_ok_and(|text| (1..=String::from_utf8_lossy(&text).lines().count()).contains(&line))
    }

    /// The project file that an agent is looking at. None for a folder, for a file elsewhere, such as the notes, and for
    /// what the app has put beside a change.
    pub(crate) fn code_at(&self, path: &Path, line: Option<u32>) -> Option<Reading> {
        let file = self.locate(path.to_str()?).ok().filter(|file| file.is_file())?;
        let path = self.path_in_change(&with_slashes(&file));
        let is_beside = |path: &Path| self.change().is_some() && path.starts_with(DETAILS);
        if is_beside(Path::new(&path)) {
            return None;
        }
        // The old version of a file that was moved has the old name.
        let moved = self.change().filter(|change| change.file(&path).is_none());
        let moved = moved.and_then(|change| change.files.iter().find(|it| it.moved_from.as_deref() == Some(&*path)));
        let path = moved.map_or(path, |file| file.path.clone());
        self.locate_in_change(&path).ok()?;
        // A line of a diff or of an old version is another one in the file itself.
        let line = line.filter(|_| !is_beside(file.strip_prefix(self.root()).unwrap_or(&file)));
        Some(Reading { path, line: line.unwrap_or(1).max(1) })
    }

    /// The real path of a file, which is the old one when the change removed it.
    pub(crate) fn locate_in_change(&self, path: &str) -> Result<PathBuf> {
        let path = self.path_in_change(path);
        let removed = |file: &ChangedFile| file.change == FileChange::Removed;
        if self.change().and_then(|change| change.file(&path)).is_some_and(removed) {
            return self.locate(&format!("{DETAILS}/old/{path}"));
        }
        self.locate(&path)
    }

    /// The path of the project file that a link leads to.
    pub(crate) fn path_in_link(&self, link: &str) -> String {
        self.path_in_change(&decoded(split_link(link).0))
    }

    /// The path of a project file, also for a link to its diff or its old version, which agents sometimes make.
    pub(crate) fn path_in_change(&self, path: &str) -> String {
        let path = plain(path);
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
            Ok(()) => tokio::fs::rename(&unfinished, self.folder.join(&id)).await.map_err(Error::io(Action::KeepCopy)),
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

    /// Keeps the lessons about changes in a project whose folder is now at `to`.
    pub async fn move_project(&self, from: &Path, to: &Path) -> Result<()> {
        // The project may be a part of the repository. When that moved, the folders around both have changed.
        let (mut old_around, mut new_around) = (from, to);
        while old_around.file_name() == new_around.file_name()
            && let (Some(old), Some(new)) = (old_around.parent(), new_around.parent())
        {
            (old_around, new_around) = (old, new);
        }
        for old in self.records().await? {
            let mut change = old.clone();
            let is_inside = old.project.starts_with(from);
            let moved = |path: &mut PathBuf| {
                if let Ok(rest) = path.strip_prefix(from) {
                    *path = if rest.as_os_str().is_empty() { to.to_owned() } else { to.join(rest) };
                } else if is_inside && let Ok(rest) = path.strip_prefix(old_around) {
                    let new = new_around.join(rest);
                    if new.exists() && !path.exists() {
                        *path = new;
                    }
                }
            };
            [&mut change.project, &mut change.repository].into_iter().chain(&mut change.worktrees).for_each(moved);
            if let Source::Folder { path } = &mut change.source {
                let mut folder = PathBuf::from(&*path);
                moved(&mut folder);
                *path = folder.to_string_lossy().into_owned();
            }
            if change != old {
                write_record(&self.folder_of(&change.id)?, &change).await?;
            }
        }
        Ok(())
    }

    /// Deletes a lesson about a change with its copy.
    pub async fn delete(&self, id: &str) -> Result<()> {
        tokio::fs::remove_dir_all(self.folder_of(id)?).await.map_err(Error::io(Action::DeleteChange))
    }

    /// The id comes from the page, so it must not lead to another folder.
    fn folder_of(&self, id: &str) -> Result<PathBuf> {
        let id = Uuid::try_parse(id).map_err(|_| Error::NoChange)?;
        Ok(self.folder.join(id.simple().to_string()))
    }

    async fn records(&self) -> Result<Vec<Change>> {
        let action = Action::FindChanges;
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

/// Writes beside the file and then renames, so a crash can't leave half a file.
async fn write_record(folder: &Path, change: &Change) -> Result<()> {
    let action = Action::SaveChange;
    let json = serde_json::to_vec_pretty(change).expect("a change holds only strings and numbers");
    let beside = folder.join(format!("{RECORD}.new"));
    tokio::fs::write(&beside, json).await.map_err(Error::io(action))?;
    tokio::fs::rename(&beside, folder.join(RECORD)).await.map_err(Error::io(action))
}

async fn read_record(folder: &Path) -> Result<Change> {
    let bytes = tokio::fs::read(folder.join(RECORD)).await.map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::NoChange,
        _ => Error::io(Action::ReadChange)(error),
    })?;
    let broken = |error: serde_json::Error| {
        let path = folder.join(RECORD).display().to_string();
        Error::BrokenSave { path, reason: error.to_string() }
    };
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
    pub set_aside: Option<Reason>,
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
    pub(crate) fn new(project: &Project, change: &Change, said: &str) -> Self {
        let linked: HashSet<String> = links_of(said).map(|link| project.path_in_link(link)).collect();
        let files = change.files.iter().map(|file| FileInChange {
            path: file.path.clone(),
            moved_from: file.moved_from.clone(),
            change: file.change,
            added_lines: file.added_lines,
            removed_lines: file.removed_lines,
            set_aside: file.set_aside,
            in_lesson: linked.contains(&file.path),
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

/// The targets of Markdown links and of the boxes in diagrams.
pub(crate) fn links_of(text: &str) -> impl Iterator<Item = &str> {
    let links = text.split("](").skip(1).filter_map(target);
    links.chain(text.lines().filter_map(|line| line.trim().strip_prefix("click ")?.split('"').nth(1)))
}

/// The target of a link, at the start of `rest`. It can have parentheses of its own, such as `app/(shop)/page.tsx`, and
/// spaces when it stands in `<>`.
fn target(rest: &str) -> Option<&str> {
    if let Some(rest) = rest.strip_prefix('<') {
        return rest.split(['>', '\n']).next();
    }
    let mut open = 0;
    let end = rest.lines().next()?.find(|character| {
        open += match character {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        open < 0
    });
    end.or_else(|| rest.find(')')).map(|end| &rest[..end])
}

/// A path without `%20` and the like, as the page reads it.
fn decoded(path: &str) -> Cow<'_, str> {
    // A stray % is part of the file name.
    percent_decode_str(path).decode_utf8().unwrap_or(Cow::Borrowed(path))
}

/// A path with slashes, without `file://`, `./` or the slash before `C:/`.
fn plain(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut path = path.strip_prefix("file://").unwrap_or(&path);
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    match path.as_bytes() {
        [b'/', drive, b':', b'/', ..] if drive.is_ascii_alphabetic() => path[1..].to_owned(),
        _ => path.to_owned(),
    }
}

/// Splits `C:/shop/a.rs:12-20`, also with `#L12` or `:12:5`, into the path and the first line, if it names one.
pub(crate) fn split_link(link: &str) -> (&str, Option<&str>) {
    let name = link.rfind(['/', '\\']).map_or(0, |slash| slash + 1);
    let Some(end) = link[name..].find([':', '#']).map(|at| name + at) else { return (link, None) };
    let line = link[end + 1..].trim_start_matches('L');
    (&link[..end], line.split(|character: char| !character.is_ascii_digit()).next())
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
    fn agents_write_a_path_in_many_ways() {
        for path in ["src/a.rs", "./src/a.rs", r".\src\a.rs"] {
            assert_eq!(plain(path), "src/a.rs");
        }
        assert_eq!(plain("file:///C:/shop/a.rs"), "C:/shop/a.rs");
        assert_eq!(plain("file:///shop/a.rs"), "/shop/a.rs");
    }

    #[test]
    fn only_files_of_the_project_are_shown_as_being_read() {
        let folder = tempfile::tempdir().unwrap();
        let shop = folder.path().join("shop");
        std::fs::create_dir_all(shop.join("src")).unwrap();
        std::fs::write(shop.join("src/a.rs"), "a").unwrap();
        std::fs::write(folder.path().join("notes.md"), "n").unwrap();
        let project = Project::open(&shop).unwrap();
        let a = |line| Some(Reading { path: "src/a.rs".into(), line });
        assert_eq!(project.code_at(&shop.join("src/a.rs"), Some(12)), a(12));
        assert_eq!(project.code_at(Path::new("src/a.rs"), None), a(1));
        for other in ["shop/src", "notes.md", "shop/none.rs"] {
            assert_eq!(project.code_at(&folder.path().join(other), None), None, "{other}");
        }
    }

    #[test]
    fn knows_where_a_lesson_links_to() {
        let text = "See [a](/copy/src/a.rs:12) and [b](src/b.rs#L3).\n```mermaid\nclick x \"/copy/c.rs:1\"\n```";
        assert_eq!(links_of(text).collect::<Vec<_>>(), ["/copy/src/a.rs:12", "src/b.rs#L3", "/copy/c.rs:1"]);
        for (link, expected) in [
            ("src/a.rs:12-20", ("src/a.rs", Some("12"))),
            ("src/a.rs:12:5", ("src/a.rs", Some("12"))),
            ("C:/shop/a.rs#L7-L9", ("C:/shop/a.rs", Some("7"))),
            (r"C:\shop\a.rs", (r"C:\shop\a.rs", None)),
        ] {
            assert_eq!(split_link(link), expected);
        }
    }
}

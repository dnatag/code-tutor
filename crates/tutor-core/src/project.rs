//! Reading the project's files. Nothing here writes to the project.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ignore::WalkBuilder;
use serde::Serialize;
use ts_rs::TS;

use crate::change::{Change, DETAILS, FileChange, Numbers, compare};
use crate::error::Action;
use crate::{Error, Result};

pub(crate) const MAX_BYTES: u64 = 1_500_000;
const MAX_FILES: usize = 20_000;

/// A path with `/` between its parts, also on Windows: for the page, and for links, where Markdown would eat a `\`.
pub(crate) fn with_slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

/// A folder with code, by its real path.
#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    /// Set when this is a frozen copy of a change.
    change: Option<Arc<Change>>,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct SourceFile {
    /// Relative to the project.
    pub path: String,
    pub lines: Vec<String>,
    /// For a file that a change touched, the numbers of each line in both versions. `lines` then has the removed
    /// lines too.
    pub numbers: Option<Vec<Numbers>>,
}

impl Project {
    pub fn open(folder: &Path) -> Result<Self> {
        let missing = || Error::NoFolder(folder.display().to_string());
        let root = dunce::canonicalize(folder).map_err(|_| missing())?;
        if !root.is_dir() {
            return Err(missing());
        }
        Ok(Self { root, change: None })
    }

    /// Opens the only folder in `copy`, which is named after the project.
    pub(crate) fn frozen(copy: &Path, change: Change) -> Result<Self> {
        let mut folders = std::fs::read_dir(copy).map_err(Error::io(Action::OpenCopy))?;
        let folder = folders.next().ok_or(Error::NoChange)?.map_err(Error::io(Action::OpenCopy))?;
        Ok(Self { change: Some(Arc::new(change)), ..Self::open(&folder.path())? })
    }

    /// The learner's own folder: for a frozen copy, the one that was open when it was made.
    pub fn original(&self) -> &Path {
        self.change().map_or(&self.root, |change| &change.project)
    }

    pub(crate) fn change(&self) -> Option<&Change> {
        self.change.as_deref()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> String {
        let name = self.root.file_name().unwrap_or(self.root.as_os_str());
        name.to_string_lossy().into_owned()
    }

    /// Fails when the system keeps the app out of the project. macOS then still tells that its files are there. It may
    /// ask the learner first, and does so again for every new version of the app.
    pub(crate) async fn check_access(&self) -> Result<()> {
        match tokio::fs::read_dir(&self.root).await {
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                Err(Error::NoAccess(self.root.display().to_string()))
            }
            _ => Ok(()), // Anything else is for the agent to say.
        }
    }

    /// The real path of a file in the project. Symlinks are followed before checking.
    pub(crate) fn locate(&self, path: &str) -> Result<PathBuf> {
        let real = dunce::canonicalize(self.root.join(path)).map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied => Error::unreadable(path)(error),
            _ => Error::NoFile(path.to_owned()),
        })?;
        if !real.starts_with(&self.root) {
            return Err(Error::OutsideProject(path.to_owned()));
        }
        Ok(real)
    }

    pub async fn read(&self, path: &str) -> Result<SourceFile> {
        if let Some((path, old, new)) = self.both_versions(path).await? {
            let (lines, numbers) = compare(&old, &new);
            return Ok(SourceFile { path, lines, numbers: Some(numbers) });
        }
        let file = self.locate_in_change(path)?;
        let info = tokio::fs::metadata(&file).await.map_err(Error::unreadable(path))?;
        if !info.is_file() {
            return Err(Error::NotAFile(path.to_owned()));
        }
        if info.len() > MAX_BYTES {
            return Err(Error::TooLarge(path.to_owned()));
        }
        let bytes = tokio::fs::read(&file).await.map_err(Error::unreadable(path))?;
        if bytes.contains(&0) {
            return Err(Error::NotText(path.to_owned()));
        }
        let relative = file.strip_prefix(&self.root).expect("locate only returns files under the root");
        Ok(SourceFile {
            path: self.path_in_change(&with_slashes(relative)),
            lines: String::from_utf8_lossy(&bytes).lines().map(str::to_owned).collect(),
            numbers: None,
        })
    }

    /// Every file that git would not ignore. For a change also the ones it removed.
    pub fn files(&self) -> Vec<String> {
        let mut files: Vec<String> = WalkBuilder::new(&self.root)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| entry.file_name() != ".git" && entry.file_name() != DETAILS)
            .build()
            .filter_map(|entry| entry.ok()) // A folder we may not read has nothing to offer.
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
            .filter_map(|entry| Some(with_slashes(entry.path().strip_prefix(&self.root).ok()?)))
            .take(MAX_FILES)
            .collect();
        let changed = self.change().into_iter().flat_map(|change| &change.files);
        files.extend(changed.filter(|file| file.change == FileChange::Removed).map(|file| file.path.clone()));
        files.sort();
        files
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn shop() -> (tempfile::TempDir, Project) {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("shop");
        fs::create_dir_all(root.join("target")).unwrap();
        fs::create_dir(base.path().join("shop-old")).unwrap();
        fs::write(root.join("a.rs"), "fn main() {\n}\n").unwrap();
        fs::write(root.join("dos.txt"), "one\r\ntwo\r\n").unwrap();
        fs::write(root.join("image"), b"a\0b").unwrap();
        fs::write(root.join(".gitignore"), "target\n").unwrap();
        fs::write(root.join("target/out.txt"), "").unwrap();
        fs::write(base.path().join("shop-old/secret.txt"), "secret").unwrap();
        let project = Project::open(&root).unwrap();
        (base, project)
    }

    #[tokio::test]
    async fn reads_a_file_as_lines_without_the_final_newline() {
        let (_base, project) = shop();
        assert_eq!(project.read("a.rs").await.unwrap().lines, ["fn main() {", "}"]);
        assert_eq!(project.read("dos.txt").await.unwrap().lines, ["one", "two"]);
        let absolute = project.root().join("a.rs");
        assert_eq!(project.read(absolute.to_str().unwrap()).await.unwrap().path, "a.rs");
    }

    #[tokio::test]
    async fn refuses_what_is_not_a_text_file_in_the_project() {
        let (base, project) = shop();
        let secret = base.path().join("shop-old/secret.txt");
        for path in ["../shop-old/secret.txt", secret.to_str().unwrap()] {
            assert!(matches!(project.read(path).await, Err(Error::OutsideProject(_))), "{path}");
        }
        assert!(matches!(project.read("none").await, Err(Error::NoFile(_))));
        assert!(matches!(project.read("target").await, Err(Error::NotAFile(_))));
        assert!(matches!(project.read("image").await, Err(Error::NotText(_))));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn does_not_follow_a_link_out_of_the_project() {
        let (base, project) = shop();
        std::os::unix::fs::symlink(base.path().join("shop-old/secret.txt"), project.root().join("link.txt")).unwrap();
        assert!(matches!(project.read("link.txt").await, Err(Error::OutsideProject(_))));
    }

    #[test]
    fn lists_files_that_are_not_ignored() {
        let (_base, project) = shop();
        assert_eq!(project.files(), [".gitignore", "a.rs", "dos.txt", "image"]);
        fs::create_dir(project.root().join("src")).unwrap();
        fs::write(project.root().join("src/b.rs"), "").unwrap();
        assert!(project.files().contains(&"src/b.rs".to_owned()), "with / on every system");
    }

    #[test]
    fn a_missing_folder_is_not_a_project() {
        let (base, _project) = shop();
        assert!(matches!(Project::open(&base.path().join("none")), Err(Error::NoFolder(_))));
        assert!(matches!(Project::open(&base.path().join("shop/a.rs")), Err(Error::NoFolder(_))));
    }
}

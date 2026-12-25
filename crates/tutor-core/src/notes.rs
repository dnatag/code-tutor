//! The agent's notes about each course. The skill also keeps them when it is used without this app,
//! so both choose the file in the same way: by the project's path, which is its first line.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tokio::io::AsyncWriteExt;

use crate::error::Action;
use crate::{Error, Project, Result};

/// The project's notes file. It is made here when there is none, so that a project with the same
/// folder name can't take it before the agent writes.
pub(crate) async fn file_for(folder: &Path, project: &Project) -> Result<PathBuf> {
    let action = Action::FindNotes;
    let name = project.name();
    let mut number = 1;
    loop {
        let file = numbered(folder, &name, number);
        match tokio::fs::OpenOptions::new().write(true).create_new(true).open(&file).await {
            Ok(mut new) => {
                new.write_all(empty(project.root()).as_bytes()).await.map_err(Error::io(action))?;
                new.flush().await.map_err(Error::io(action))?;
                return Ok(file);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(Error::io(action)(error)),
        }
        let text = tokio::fs::read(&file).await.map_err(Error::io(action))?;
        if belongs_to(&String::from_utf8_lossy(&text), project.root()) {
            return Ok(file);
        }
        number += 1;
    }
}

/// The notes of a project whose folder may be gone. None when there aren't any.
pub(crate) async fn find(folder: &Path, name: &str, root: &Path) -> Result<Option<PathBuf>> {
    for number in 1.. {
        let file = numbered(folder, name, number);
        match tokio::fs::read(&file).await {
            Ok(text) if belongs_to(&String::from_utf8_lossy(&text), root) => return Ok(Some(file)),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => break,
            Err(error) => return Err(Error::io(Action::FindNotes)(error)),
        }
    }
    Ok(None)
}

/// Adds the notes in `from` to those in `to`, which may already have some. `change` is applied to them on the way.
pub(crate) async fn add(from: &Path, to: &Path, change: impl Fn(&str) -> String) -> Result<()> {
    let action = Action::MoveNotes;
    let old = tokio::fs::read_to_string(from).await.map_err(Error::io(action))?;
    let new = tokio::fs::read_to_string(to).await.map_err(Error::io(action))?;
    // The first line says whose notes they are, however the agent wrote it.
    let old = change(old.split_once('\n').map_or("", |(_, rest)| rest));
    if old.trim().is_empty() || new.contains(&old) {
        return Ok(()); // They are there already when an earlier attempt broke off.
    }
    let new = format!("{}\n{old}", if new.ends_with('\n') { &new[..new.len() - 1] } else { &new });
    tokio::fs::write(to, new).await.map_err(Error::io(action))
}

/// Forgets what the notes say, but keeps the file for this project.
pub(crate) async fn clear(file: &Path, root: &Path) -> Result<()> {
    tokio::fs::write(file, empty(root)).await.map_err(Error::io(Action::ClearNotes))
}

/// Clears the notes of a project whose folder may be gone. The file stays, because without it, the search for the
/// notes of another project with the same folder name would stop too early.
pub(crate) async fn forget(folder: &Path, name: &str, root: &Path) -> Result<()> {
    match find(folder, name, root).await? {
        Some(file) => clear(&file, root).await,
        None => Ok(()),
    }
}

fn numbered(folder: &Path, name: &str, number: usize) -> PathBuf {
    match number {
        1 => folder.join(format!("{name}.md")),
        _ => folder.join(format!("{name}-{number}.md")),
    }
}

fn empty(root: &Path) -> String {
    format!("{}\n", root.display())
}

/// Agents write the first line, so there may be something around the path, such as `# ` or backticks.
/// The path may also lead through a symlink.
fn belongs_to(notes: &str, root: &Path) -> bool {
    let first = notes.lines().next().unwrap_or_default();
    let start = if cfg!(windows) {
        first.find(":\\").or_else(|| first.find(":/")).and_then(|colon| colon.checked_sub(1))
    } else {
        first.find('/')
    };
    let after_words = start.and_then(|start| first.get(start..)).unwrap_or_default();
    [first, after_words].iter().any(|path| {
        let path = Path::new(path.trim_matches(|character: char| character == '`' || character.is_whitespace()));
        path == root || dunce::canonicalize(path).is_ok_and(|real| real == root)
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn projects(base: &Path, folders: &[&str]) -> Vec<Project> {
        let open = |folder: &&str| {
            fs::create_dir_all(base.join(folder)).unwrap();
            Project::open(&base.join(folder)).unwrap()
        };
        folders.iter().map(open).collect()
    }

    #[tokio::test]
    async fn projects_with_the_same_name_have_their_own_notes() {
        let base = tempfile::tempdir().unwrap();
        let projects = projects(base.path(), &["one/shop", "two/shop", "shop-2"]);
        let mut files = Vec::new();
        for project in &projects {
            files.push(file_for(base.path(), project).await.unwrap());
        }
        assert_eq!(files, ["shop.md", "shop-2.md", "shop-2-2.md"].map(|name| base.path().join(name)));
        for (project, file) in projects.iter().zip(&files) {
            assert_eq!(file_for(base.path(), project).await.unwrap(), *file, "it stays the same");
        }
    }

    #[tokio::test]
    async fn finds_notes_that_an_agent_wrote() {
        let base = tempfile::tempdir().unwrap();
        let project = projects(base.path(), &["shop", "shop-old"]).remove(0);
        let file = base.path().join("shop.md");
        let root = project.root().display();
        for first in [format!("{root}"), format!("# {root}/"), format!("Project: `{root}`  ")] {
            fs::write(&file, format!("{first}\n\n## Course\n")).unwrap();
            assert_eq!(file_for(base.path(), &project).await.unwrap(), file, "{first}");
        }
        assert!(!belongs_to(&format!("{root}-old\n"), project.root()));
        assert!(!belongs_to("", project.root()));
    }

    #[cfg(unix)]
    #[test]
    fn a_path_through_a_link_is_the_same_project() {
        let base = tempfile::tempdir().unwrap();
        let project = projects(base.path(), &["shop"]).remove(0);
        let link = base.path().join("link");
        std::os::unix::fs::symlink(project.root(), &link).unwrap();
        assert!(belongs_to(&link.display().to_string(), project.root()));
    }
}

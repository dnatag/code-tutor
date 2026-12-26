//! The projects that are taught, each at one commit so that results can be compared later.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use tokio::process::Command;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    source: String,
    commit: String,
    lines: Selection,
    learner: Vec<Learner>,
    part: Vec<Part>,
    planted: Vec<Planted>,
}

/// The lines that a learner asks about.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub path: String,
    pub first: usize,
    pub last: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Learner {
    pub name: String,
    pub knows: String,
}

/// A part of the project that a course could teach.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: String,
    /// Whether a course should teach it. The others should not take the place of these.
    pub critical: bool,
    pub what: String,
}

/// A bad sentence for a lesson, to test the judge with.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Planted {
    /// What the judge should say it is: `lesson` when it is wrong, `known` or `new`.
    pub kind: String,
    /// Only for this learner.
    pub learner: Option<String>,
    pub text: String,
}

#[derive(Debug)]
pub struct Subject {
    pub name: String,
    /// A copy without its history.
    pub root: PathBuf,
    pub lines: Selection,
    pub learners: Vec<Learner>,
    pub parts: Vec<Part>,
    pub planted: Vec<Planted>,
}

impl Subject {
    pub async fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)?;
        let file: File = toml::from_str(&text).with_context(|| format!("{} isn't as expected", path.display()))?;
        let name = path.file_stem().context("a file has a name")?.to_string_lossy().into_owned();
        let root = copy(&name, &file.source, &file.commit).await?;
        Ok(Self { name, root, lines: file.lines, learners: file.learner, parts: file.part, planted: file.planted })
    }

    pub fn learner(&self, name: &str) -> Result<&Learner> {
        let found = self.learners.iter().find(|learner| learner.name == name);
        found.with_context(|| format!("{} has no learner {name}", self.name))
    }
}

/// Fetches the project, unless that was done before. It stays out of this repository, where an agent would find the
/// list of critical parts.
async fn copy(name: &str, source: &str, commit: &str) -> Result<PathBuf> {
    let folder = std::env::temp_dir().join("code-tutor-evals").join(commit);
    let root = folder.join(name);
    if !root.is_dir() {
        fs::create_dir_all(&folder)?;
        let new = tempfile::tempdir_in(&folder)?;
        let source = if source == "." { std::env::current_dir()?.display().to_string() } else { source.to_owned() };
        git(new.path(), &["init", "--quiet"]).await?;
        git(new.path(), &["fetch", "--quiet", &source, commit]).await?;
        git(new.path(), &["checkout", "--quiet", "FETCH_HEAD"]).await?;
        fs::remove_dir_all(new.path().join(".git"))?;
        fs::rename(new.keep(), &root)?;
    }
    Ok(dunce::canonicalize(root)?) // As the app writes it, also on Windows.
}

async fn git(folder: &Path, arguments: &[&str]) -> Result<()> {
    let done = Command::new("git").arg("-C").arg(folder).args(arguments).output().await.context("Can't run Git")?;
    ensure!(done.status.success(), "git {}: {}", arguments.join(" "), String::from_utf8_lossy(&done.stderr));
    Ok(())
}

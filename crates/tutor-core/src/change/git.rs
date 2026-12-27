//! Reading a repository with the learner's own Git, without writing anything into it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::error::Action;
use crate::{Error, Result};

/// Git in one folder of a repository.
#[derive(Debug, Clone)]
pub(super) struct Git {
    folder: PathBuf,
    search_path: String,
    /// Used instead of the repository's own index, which must not be touched.
    index: Option<PathBuf>,
}

/// Options for every diff, so that the repository can't run programs or change the output.
pub(super) const PLAIN_DIFF: [&str; 3] = ["--no-ext-diff", "--no-textconv", "--no-color"];

impl Git {
    pub fn new(folder: &Path, search_path: &str) -> Self {
        Self { folder: folder.to_owned(), search_path: search_path.to_owned(), index: None }
    }

    pub fn at(&self, folder: &Path) -> Self {
        Self { folder: folder.to_owned(), ..self.clone() }
    }

    pub fn with_index(&self, index: PathBuf) -> Self {
        Self { index: Some(index), ..self.clone() }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        // Windows doesn't look at the PATH given to the new process.
        let program = which::which_in_global("git", Some(&self.search_path)).ok().and_then(|mut found| found.next());
        let mut command = Command::new(program.unwrap_or_else(|| "git".into()));
        // Neither hooks nor a file watcher, which the repository could choose.
        command.args(["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false", "-c", "core.quotePath=false"]);
        command.arg("-C").arg(&self.folder).args(arguments);
        command.env("PATH", &self.search_path).env("LC_ALL", "C");
        command.env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");
        for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(variable); // Set when the app is started from a Git hook.
        }
        if let Some(index) = &self.index {
            command.env("GIT_INDEX_FILE", index);
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
    }

    pub async fn run(&self, arguments: &[&str]) -> Result<String> {
        self.run_with(arguments, "").await
    }

    /// Runs Git with some text as its input.
    pub async fn run_with(&self, arguments: &[&str], input: &str) -> Result<String> {
        let (written, output) = self.output(arguments, input).await?;
        let said = said(&output)?;
        written.map_err(Error::io(Action::RunGit))?;
        Ok(said)
    }

    /// The first line of what a command finds. Only for commands that exit with 1 when there is nothing to find, and
    /// with another code when something is wrong.
    pub async fn find(&self, arguments: &[&str]) -> Result<Option<String>> {
        let (_, output) = self.output(arguments, "").await?;
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        Ok(Some(first_line(&said(&output)?)))
    }

    /// What Git answered, and whether it took all of the input.
    async fn output(&self, arguments: &[&str], input: &str) -> Result<(std::io::Result<()>, Output)> {
        let mut command = self.command(arguments);
        if !input.is_empty() {
            command.stdin(Stdio::piped());
        }
        let mut process = command.spawn().map_err(|error| match error.kind() {
            ErrorKind::NotFound => Error::NoGit,
            _ => Error::io(Action::StartGit)(error),
        })?;
        let stdin = process.stdin.take();
        let write = async move {
            match stdin {
                Some(mut stdin) => stdin.write_all(input.as_bytes()).await,
                None => Ok(()),
            }
        };
        // At the same time, because Git may answer before it has read everything.
        let (written, output) = tokio::join!(write, process.wait_with_output());
        Ok((written, output.map_err(Error::io(Action::RunGit))?))
    }

    /// The first line of the output.
    pub async fn line(&self, arguments: &[&str]) -> Result<String> {
        Ok(first_line(&self.run(arguments).await?))
    }

    /// The parts of an output that separates them with a zero byte.
    pub async fn list(&self, arguments: &[&str]) -> Result<Vec<String>> {
        let output = self.run(arguments).await?;
        Ok(output.split('\0').filter(|part| !part.is_empty()).map(str::to_owned).collect())
    }
}

fn said(output: &Output) -> Result<String> {
    if !output.status.success() {
        let problem = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Git(problem.lines().next().unwrap_or("it gave no reason").to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}

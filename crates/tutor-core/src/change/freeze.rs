//! Copying one change into the app's own folder. Nothing here writes to the original.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::find::{Repository, Start, uncommitted};
use super::git::{Git, PLAIN_DIFF};
use super::{Change, ChangedFile, DETAILS, FileChange, LeftOut, RECORD, Source, counts, text_of, unified};
use crate::project::with_slashes;
use crate::{Error, Result};

const MAX_FILE: u64 = 20_000_000;
/// Larger files are copied, but not compared.
const MAX_TEXT: usize = 1_500_000;
/// How often to copy again when files changed meanwhile.
const ATTEMPTS: usize = 3;

const LOCK_FILES: [&str; 14] = [
    "Cargo.lock",
    "Gemfile.lock",
    "Package.resolved",
    "Pipfile.lock",
    "bun.lock",
    "bun.lockb",
    "composer.lock",
    "deno.lock",
    "flake.lock",
    "go.sum",
    "package-lock.json",
    "pnpm-lock.yaml",
    "uv.lock",
    "yarn.lock",
];

/// What to copy, with the state of the original.
pub(super) struct Plan<'a> {
    repository: &'a Repository,
    project: PathBuf,
    home: PathBuf,
    source: Source,
    name: String,
    branch: Option<String>,
    /// What the learner chose to compare it with.
    base: Option<String>,
    head: String,
    start: Start,
    state: String,
}

/// The folder with the repository's data, which all its worktrees share.
pub(super) async fn home_of(repository: &Repository) -> Result<PathBuf> {
    let home = repository.git.line(&["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    dunce::canonicalize(&home).map_err(Error::io("find the repository"))
}

/// Tells two states of the original apart: its commit, and the size and time of every file that isn't committed.
async fn state_of(git: &Git, source: &Source) -> Result<(String, String, usize)> {
    match source {
        Source::Branch { name } => {
            let head = git.line(&["rev-parse", "--verify", &format!("refs/heads/{name}^{{commit}}")]).await?;
            Ok((head.clone(), head, 0))
        }
        Source::Folder { path } => {
            let git = git.at(Path::new(path));
            let head = git.line(&["rev-parse", "--verify", "HEAD^{commit}"]).await?;
            let files = uncommitted(&git).await?;
            let mut state = head.clone();
            for file in &files {
                let info = fs::symlink_metadata(Path::new(path).join(file)).ok();
                let changed = info.as_ref().and_then(|info| info.modified().ok()?.duration_since(UNIX_EPOCH).ok());
                let size = info.map(|info| info.len());
                state.push_str(&format!("\n{file} {size:?} {:?}", changed.map(|changed| changed.as_nanos())));
            }
            Ok((head, state, files.len()))
        }
    }
}

pub(super) async fn is_current(change: &Change, search_path: &str) -> Result<bool> {
    // The worktree may be gone, but then the original certainly isn't as it was.
    match state_of(&Git::new(&change.repository, search_path), &change.source).await {
        Ok((_, state, _)) => Ok(state == change.state),
        Err(Error::Git(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

impl<'a> Plan<'a> {
    pub async fn new(
        repository: &'a Repository,
        project: &Path,
        source: &Source,
        base: Option<&str>,
    ) -> Result<Plan<'a>> {
        let (name, branch) = match source {
            Source::Branch { name } => (name.clone(), Some(name.clone())),
            Source::Folder { path } => {
                // Only a worktree of this repository, because the path comes from the page.
                let known = repository.worktrees.iter().find(|worktree| worktree.path == Path::new(path));
                let branch = known.ok_or(Error::NoChange)?.branch.clone();
                let folder = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
                (branch.clone().unwrap_or(folder), branch)
            }
        };
        let (head, state, uncommitted_files) = state_of(&repository.git, source).await?;
        let start = repository.start(&head, branch.as_deref(), base).await?;
        if start.commit == head && uncommitted_files == 0 {
            return Err(Error::NothingChanged);
        }
        let (project, home) = (project.to_owned(), home_of(repository).await?);
        let (source, base) = (source.clone(), base.map(str::to_owned));
        Ok(Self { repository, project, home, source, name, branch, base, head, start, state })
    }

    pub fn is_same_as(&self, change: &Change) -> bool {
        change.repository == self.home
            && change.source == self.source
            && change.base == self.start.base
            && change.state == self.state
            && !change.unsettled
    }

    /// Copies the change to `folder`, which must not exist yet.
    pub async fn copy(mut self, id: String, folder: &Path) -> Result<()> {
        let copy = folder.join("copy").join(self.repository.name());
        let mut attempt = 1;
        let (state, uncommitted_files, files, left_out, unsettled) = loop {
            let (head, before, _) = state_of(&self.repository.git, &self.source).await?;
            if head != self.head {
                self.start = self.repository.start(&head, self.branch.as_deref(), self.base.as_deref()).await?;
                self.head = head;
            }
            fs::create_dir_all(copy.join(DETAILS)).map_err(Error::io("make a folder for the copy"))?;
            let left_out = match &self.source {
                Source::Folder { path } => self.copy_folder(Path::new(path), &copy).await?,
                Source::Branch { .. } => self.copy_commit(folder, &copy).await?,
            };
            let files = self.changed_files(folder, &copy, &left_out).await?;
            let (_, after, uncommitted_files) = state_of(&self.repository.git, &self.source).await?;
            if before == after || attempt == ATTEMPTS {
                // The state from before the copy, so that a change during it counts as one that came later.
                let unsettled = before != after;
                break (before, uncommitted_files, files, left_out, unsettled);
            }
            attempt += 1;
            fs::remove_dir_all(&copy).map_err(Error::io("start the copy again"))?;
        };
        if files.is_empty() && left_out.is_empty() {
            return Err(Error::NothingChanged);
        }
        let messages = if self.start.commit == self.head {
            String::new()
        } else {
            let range = format!("{}..{}", self.start.commit, self.head);
            self.repository.git.run(&["log", "--no-merges", "--max-count=200", "--format=%h %s%n%n%b", &range]).await?
        };
        let change = Change {
            id,
            project: self.project,
            repository: self.home,
            worktrees: self.repository.worktrees.iter().map(|worktree| worktree.path.clone()).collect(),
            source: self.source,
            name: self.name,
            base: self.start.base,
            commits: self.start.commits,
            uncommitted_files,
            taken_at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs()),
            state,
            unsettled,
            files,
            left_out,
        };
        let action = "save the copy";
        fs::write(copy.join(DETAILS).join("summary.md"), summary(&change, &messages)).map_err(Error::io(action))?;
        let json = serde_json::to_vec_pretty(&change).expect("a change holds only strings and numbers");
        fs::write(folder.join(RECORD), json).map_err(Error::io(action))
    }

    /// Tracked files as they are on disk now, and new files that Git doesn't ignore.
    async fn copy_folder(&self, from: &Path, copy: &Path) -> Result<Vec<LeftOut>> {
        let git = self.repository.git.at(from);
        let top = git.line(&["rev-parse", "--show-toplevel"]).await?;
        let git = git.at(Path::new(&top));
        let tracked = git.list(&["ls-files", "-z", "--cached"]).await?;
        let new = git.list(&["ls-files", "-z", "--others", "--exclude-standard"]).await?;
        // Without a commit, every file counts as new. Then a secret is rather left out than copied.
        let committed = git.list(&["ls-tree", "-r", "-z", "--name-only", "--full-tree", "HEAD"]).await;
        let committed: HashSet<String> = committed.unwrap_or_default().into_iter().collect();
        let from = dunce::canonicalize(top).map_err(Error::io("find the changed files"))?;
        let copy = copy.to_owned();
        let copying = tokio::task::spawn_blocking(move || {
            // A file with a merge conflict is in the index three times.
            let mut seen = HashSet::new();
            let mut left_out = Vec::new();
            for path in tracked.into_iter().chain(new).filter(|path| seen.insert(path.clone())) {
                match copy_file(&from, &copy, &path, !committed.contains(&path)) {
                    Ok(None) => {}
                    Ok(Some(reason)) => left_out.push(LeftOut { path, reason: reason.to_owned() }),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {} // Deleted meanwhile.
                    Err(error) => return Err(Error::io(format!("copy {path}"))(error)),
                }
            }
            leave_out_links(&copy, &mut left_out)?;
            Ok(left_out)
        });
        copying.await.expect("copying files does not panic")
    }

    /// The files of the last commit, for a branch that isn't checked out.
    async fn copy_commit(&self, folder: &Path, copy: &Path) -> Result<Vec<LeftOut>> {
        let head = &self.head;
        let git = self.repository.git.with_index(folder.join("index"));
        git.run(&["read-tree", head]).await?;
        let mut left_out = Vec::new();
        let mut wanted = String::new();
        for line in git.list(&["ls-tree", "-r", "-z", "--long", "--full-tree", head]).await? {
            // Such as `100644 blob 1234abcd     120<tab>src/lib.rs`, without a size for another repository.
            let Some((facts, path)) = line.split_once('\t') else { continue };
            let size = facts.split_whitespace().last().and_then(|size| size.parse().ok());
            if let Some(reason) = unwanted(path).or(if size.is_none() { Some(REPOSITORY) } else { too_large(size) }) {
                left_out.push(LeftOut { path: path.to_owned(), reason: reason.to_owned() });
            } else {
                wanted.push_str(path);
                wanted.push('\0');
            }
        }
        git.run_with(&["checkout-index", "--quiet", "--force", "-z", "--stdin", &prefix(copy)], &wanted).await?;
        leave_out_links(copy, &mut left_out)?;
        Ok(left_out)
    }

    /// Finds what is different, and saves the old files and the diffs for the agent.
    async fn changed_files(&self, folder: &Path, copy: &Path, left_out: &[LeftOut]) -> Result<Vec<ChangedFile>> {
        let mut diff = vec!["diff", "--name-status", "-z", "--find-renames", "--ignore-submodules=dirty"];
        diff.extend(PLAIN_DIFF);
        diff.push(&self.start.commit);
        let mut found: BTreeMap<String, (FileChange, Option<String>)> = BTreeMap::new();
        let git = match &self.source {
            Source::Branch { .. } => {
                diff.push(&self.head);
                self.repository.git.clone()
            }
            Source::Folder { path } => {
                let top = self.repository.git.at(Path::new(path)).line(&["rev-parse", "--show-toplevel"]).await?;
                let git = self.repository.git.at(Path::new(&top));
                for path in git.list(&["ls-files", "-z", "--others", "--exclude-standard"]).await? {
                    found.insert(path, (FileChange::Added, None));
                }
                git
            }
        };
        let mut parts = git.list(&diff).await?.into_iter();
        while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
            match status.chars().next() {
                Some('R') => {
                    if let Some(new) = parts.next() {
                        found.insert(new, (FileChange::Changed, Some(path)));
                    }
                }
                Some('A') => {
                    found.insert(path, (FileChange::Added, None));
                }
                // Removed from Git, but still there as a new file.
                Some('D') if !found.contains_key(&path) => {
                    found.insert(path, (FileChange::Removed, None));
                }
                _ => {
                    found.insert(path, (FileChange::Changed, None));
                }
            }
        }
        let skipped: HashSet<&str> = left_out.iter().map(|file| file.path.as_str()).collect();
        found.retain(|path, _| !skipped.contains(path.as_str()));

        let details = copy.join(DETAILS);
        self.save_old_files(folder, &details.join("old"), &found).await?;
        let copy = copy.to_owned();
        let comparing = tokio::task::spawn_blocking(move || {
            let files = found
                .into_iter()
                .filter_map(|(path, (change, moved_from))| compare_file(&copy, path, change, moved_from).transpose());
            files.collect::<io::Result<Vec<_>>>()
        });
        comparing.await.expect("comparing files does not panic").map_err(Error::io("compare the files"))
    }

    async fn save_old_files(
        &self,
        folder: &Path,
        old: &Path,
        found: &BTreeMap<String, (FileChange, Option<String>)>,
    ) -> Result<()> {
        fs::create_dir_all(old).map_err(Error::io("save the old files"))?;
        let changed = found.iter().filter(|(_, (change, _))| *change != FileChange::Added);
        let paths = changed.map(|(path, (_, from))| from.as_ref().unwrap_or(path));
        let paths: String = paths.filter(|path| unwanted(path).is_none()).map(|path| format!("{path}\0")).collect();
        if paths.is_empty() {
            return Ok(());
        }
        let git = self.repository.git.with_index(folder.join("old-index"));
        git.run(&["read-tree", &self.start.commit]).await?;
        git.run_with(&["checkout-index", "--quiet", "--force", "-z", "--stdin", &prefix(old)], &paths).await?;
        for link in links_in(old).map_err(Error::io("save the old files"))? {
            fs::remove_file(old.join(link)).map_err(Error::io("save the old files"))?;
        }
        Ok(())
    }
}

fn prefix(folder: &Path) -> String {
    format!("--prefix={}/", with_slashes(folder))
}

const OUTSIDE: &str = "a link that leads out of the project";
const REPOSITORY: &str = "another repository";

/// Why a path can't be in a copy, whatever is in the file.
fn unwanted(path: &str) -> Option<&'static str> {
    if path == DETAILS || path.starts_with(&format!("{DETAILS}/")) {
        Some("code-tutor uses this name itself")
    } else if path.contains(char::REPLACEMENT_CHARACTER) {
        Some("its name isn't valid text")
    } else {
        None
    }
}

fn too_large(size: Option<u64>) -> Option<&'static str> {
    size.is_some_and(|size| size > MAX_FILE).then_some("too large")
}

/// Takes links out of a copy that lead out of it, by themselves or by way of another link.
fn leave_out_links(copy: &Path, left_out: &mut Vec<LeftOut>) -> Result<()> {
    let action = "check the links in the copy";
    let root = dunce::canonicalize(copy).map_err(Error::io(action))?;
    for link in links_in(copy).map_err(Error::io(action))? {
        let target = fs::read_link(copy.join(&link)).map_err(Error::io(action))?;
        let good = match dunce::canonicalize(copy.join(&link)) {
            Ok(real) => real.starts_with(&root),
            Err(error) => error.kind() == io::ErrorKind::NotFound, // Such as a link to a file that was left out.
        };
        if !good || !stays_inside(&link, &target) {
            fs::remove_file(copy.join(&link)).map_err(Error::io(action))?;
            left_out.push(LeftOut { path: with_slashes(&link), reason: OUTSIDE.to_owned() });
        }
    }
    Ok(())
}

/// Whether a folder on the way to `path` is a link. Git doesn't follow it, so the file itself is gone.
fn is_behind_link(root: &Path, path: &str) -> bool {
    let folders = Path::new(path).ancestors().skip(1).filter(|folder| !folder.as_os_str().is_empty());
    folders.into_iter().any(|folder| root.join(folder).is_symlink())
}

/// Copies one file. Returns the reason when it is left out.
fn copy_file(from: &Path, to: &Path, path: &str, is_new: bool) -> io::Result<Option<&'static str>> {
    if let Some(reason) = unwanted(path) {
        return Ok(Some(reason));
    }
    if is_behind_link(from, path) {
        return Err(io::ErrorKind::NotFound.into());
    }
    if is_new && looks_secret(path) {
        return Ok(Some("may hold a password or key"));
    }
    let source = from.join(path);
    let info = fs::symlink_metadata(&source)?;
    if info.is_dir() {
        return Ok(Some(REPOSITORY));
    }
    if let Some(reason) = too_large(Some(info.len())) {
        return Ok(Some(reason));
    }
    let copy = to.join(path);
    if let Some(folder) = copy.parent() {
        fs::create_dir_all(folder)?;
    }
    if !info.is_symlink() {
        if !info.is_file() {
            return Ok(Some("not a file")); // Reading a pipe would never end.
        }
        fs::copy(&source, &copy)?;
        return Ok(None);
    }
    let target = fs::read_link(&source)?;
    if !stays_inside(Path::new(path), &target) {
        return Ok(Some(OUTSIDE));
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &copy)?;
    #[cfg(windows)]
    if source.is_file() {
        // Making a link needs special rights there, so this copies what it leads to in the end.
        let real = dunce::canonicalize(&source)?;
        if !real.starts_with(from) {
            return Ok(Some(OUTSIDE));
        }
        if looks_secret(&with_slashes(&real)) {
            return Ok(Some("may hold a password or key"));
        }
        if let Some(reason) = too_large(Some(fs::metadata(&real)?.len())) {
            return Ok(Some(reason));
        }
        fs::copy(&real, &copy)?;
    }
    Ok(None)
}

/// Whether a link at `path` leads to somewhere in the same project.
fn stays_inside(path: &Path, target: &Path) -> bool {
    let mut depth = path.components().count().saturating_sub(1);
    for part in target.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

fn links_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut links = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                waiting.push(entry.path());
            } else if kind.is_symlink()
                && let Ok(path) = entry.path().strip_prefix(folder)
            {
                links.push(path.to_owned());
            }
        }
    }
    Ok(links)
}

/// Judges only by the name, and only new files: what is committed is already in the repository for all to read.
fn looks_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    if ["example", "sample", "template"].iter().any(|word| name.contains(word)) {
        return false;
    }
    let endings = [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx", ".tfstate", ".tfvars"];
    let names = ["credentials", "credentials.json", "secrets.json", "secrets.yaml", "secrets.yml", "secrets.toml"];
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("service-account")
        || [".npmrc", ".netrc", ".pypirc", ".pgpass", ".htpasswd"].contains(&name.as_str())
        || names.contains(&name.as_str())
        || endings.iter().any(|ending| name.ends_with(ending))
}

/// Compares a file with its old version. None when there is no difference after all.
fn compare_file(
    copy: &Path,
    path: String,
    change: FileChange,
    moved_from: Option<String>,
) -> io::Result<Option<ChangedFile>> {
    let read = |file: PathBuf| match fs::read(file) {
        Ok(bytes) => Ok(bytes),
        // A link that was left out, or a file that is gone.
        Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::IsADirectory) => Ok(Vec::new()),
        Err(error) => Err(error),
    };
    let details = copy.join(DETAILS);
    let old = match change {
        FileChange::Added => Vec::new(),
        _ => read(details.join("old").join(moved_from.as_ref().unwrap_or(&path)))?,
    };
    let new = if change == FileChange::Removed { Vec::new() } else { read(copy.join(&path))? };
    if change == FileChange::Changed && old == new && moved_from.is_none() {
        return Ok(None);
    }
    let (old_text, new_text) = (text_of(&old), text_of(&new));
    let set_aside = set_aside(&path, &old, &new)
        .or((change == FileChange::Changed && old != new && old_text == new_text).then_some("only line endings"));
    let (mut added_lines, mut removed_lines) = (0, 0);
    if set_aside.is_none() {
        let diff;
        (added_lines, removed_lines, diff) = unified(&old_text, &new_text, &path);
        let file = details.join("diff").join(format!("{path}.diff"));
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, diff)?;
    }
    let set_aside = set_aside.map(str::to_owned);
    Ok(Some(ChangedFile { path, moved_from, change, added_lines, removed_lines, set_aside }))
}

fn set_aside(path: &str, old: &[u8], new: &[u8]) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if LOCK_FILES.contains(&name) {
        Some("lock file")
    } else if name.contains(".min.") || name.ends_with(".map") {
        Some("generated")
    } else if old.contains(&0) || new.contains(&0) {
        Some("not text")
    } else if old.len().max(new.len()) > MAX_TEXT {
        Some("too large")
    } else {
        None
    }
}

/// What the agent reads first.
fn summary(change: &Change, messages: &str) -> String {
    let counts = counts(&change.files);
    let count = |kind| counts.get(kind).copied().unwrap_or_default();
    let mut text = format!("# {}\n\n", change.name);
    match &change.base {
        Some(base) => text.push_str(&format!("Compared with `{base}`, where this work began.\n")),
        None => text.push_str("Only work that isn't committed yet.\n"),
    }
    text.push_str(&format!(
        "{} commits, {} files with uncommitted work.\n{} files added, {} changed, {} removed.\n\n## Files\n\n",
        change.commits,
        change.uncommitted_files,
        count("added"),
        count("changed"),
        count("removed")
    ));
    for file in &change.files {
        let kind = match (file.change, &file.moved_from) {
            (_, Some(from)) => format!("moved from {from}"),
            (FileChange::Added, None) => "added".to_owned(),
            (FileChange::Changed, None) => "changed".to_owned(),
            (FileChange::Removed, None) => "removed".to_owned(),
        };
        let size = match &file.set_aside {
            Some(reason) => format!("{reason}, no diff"),
            None => format!("+{} -{}", file.added_lines, file.removed_lines),
        };
        text.push_str(&format!("- {}: {kind}, {size}\n", file.path));
    }
    if !messages.trim().is_empty() {
        text.push_str(&format!("\n## Commit messages, newest first\n\n{messages}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_must_stay_inside() {
        let inside = |path: &str, target: &str| stays_inside(Path::new(path), Path::new(target));
        assert!(inside("CLAUDE.md", "AGENTS.md"));
        assert!(inside("docs/a.md", "../b.md"));
        assert!(!inside("a.md", "../b.md"));
        assert!(!inside("docs/a.md", "x/../../../b.md"));
        #[cfg(unix)]
        assert!(!inside("a.md", "/etc/hosts"));
    }

    #[tokio::test]
    async fn a_commit_after_planning_is_copied_too() {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let shop = root.join("shop");
        fs::create_dir(&shop).unwrap();
        let path = std::env::var("PATH").unwrap();
        let git = Git::new(&shop, &path);
        let commit = async |name: &str| {
            fs::write(shop.join(name), name).unwrap();
            git.run(&["add", name]).await.unwrap();
            let identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgSign=false"];
            git.run(&[&identity[..], &["commit", "--quiet", "--message", name]].concat()).await.unwrap();
        };
        git.run(&["init", "--quiet", "--initial-branch=main"]).await.unwrap();
        commit("a").await;
        git.run(&["switch", "--quiet", "--create", "feature"]).await.unwrap();
        commit("b").await;

        let repository = Repository::open(&shop, &path).await.unwrap();
        let source = Source::Branch { name: "feature".into() };
        let plan = Plan::new(&repository, &shop, &source, None).await.unwrap();
        commit("c").await;
        let copy = root.join("copy");
        plan.copy("id".into(), &copy).await.unwrap();

        let change: Change = serde_json::from_slice(&fs::read(copy.join(RECORD)).unwrap()).unwrap();
        assert_eq!(change.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(change.commits, 2);
    }

    #[test]
    fn names_that_look_secret() {
        for path in [".env", "app/.env.local", "prod.env", "keys/server.pem", "id_ed25519", "config/secrets.yml"] {
            assert!(looks_secret(path), "{path}");
        }
        for path in [".env.example", "src/environment.rs", "src/key.rs", "docs/secrets.md", "monkey.ts"] {
            assert!(!looks_secret(path), "{path}");
        }
    }

    #[test]
    fn sets_aside_what_teaches_nothing() {
        assert_eq!(set_aside("app/Cargo.lock", b"", b"x"), Some("lock file"));
        assert_eq!(set_aside("logo.png", b"", b"\0"), Some("not text"));
        assert_eq!(set_aside("src/lock.rs", b"a", b"b"), None);
    }
}

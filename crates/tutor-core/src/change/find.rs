//! Finding work that isn't on the main branch yet, in every worktree and branch of a repository.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use ts_rs::TS;

use super::git::Git;
use crate::{Error, Result};

/// Branches that other work starts from, the most likely one first.
const MAIN_BRANCHES: [&str; 6] = ["main", "master", "develop", "development", "dev", "trunk"];
const MAX_BRANCHES: usize = 100;
/// How many copies of Git run at the same time.
const AT_ONCE: usize = 8;

/// Where a change is.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum Source {
    /// A folder with a checkout, including what isn't committed.
    Folder { path: String },
    /// A branch that isn't checked out anywhere.
    Branch { name: String },
}

/// Work that can be taught.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct FoundChange {
    pub source: Source,
    /// The branch, or the folder when no branch is checked out there.
    pub name: String,
    /// The branch it is compared with. None when only uncommitted work counts.
    pub base: Option<String>,
    pub commits: usize,
    pub uncommitted_files: usize,
    /// When it last changed, in seconds since 1970.
    #[ts(type = "number")]
    pub at: u64,
    /// Whether it is in the folder that is open.
    pub here: bool,
}

/// The starting point of a change.
pub(super) struct Start {
    /// The branch it is compared with. None when only uncommitted work counts.
    pub base: Option<String>,
    pub commit: String,
    pub commits: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Worktree {
    pub path: PathBuf,
    pub head: String,
    pub branch: Option<String>,
}

/// A repository, with what doesn't change while looking around in it.
#[derive(Debug, Clone)]
pub(super) struct Repository {
    pub git: Git,
    pub worktrees: Vec<Worktree>,
    /// Main branches that exist here, also those of `origin`, which may be newer.
    mains: Vec<String>,
    /// The branch that `origin` calls its default.
    default: Option<String>,
}

impl Repository {
    pub async fn open(folder: &Path, search_path: &str) -> Result<Self> {
        let git = Git::new(folder, search_path);
        match git.line(&["rev-parse", "--git-dir"]).await {
            Err(Error::Git(_)) => return Err(Error::NotInGit),
            other => other?,
        };
        // Some commands read paths from the folder they run in, and the project may be a folder inside the repository.
        let git = match git.line(&["rev-parse", "--show-toplevel"]).await {
            Ok(top) => git.at(Path::new(&top)),
            Err(Error::Git(_)) => git, // A bare repository has no checkout.
            Err(error) => return Err(error),
        };
        let worktrees = worktrees(&git.run(&["worktree", "list", "--porcelain"]).await?);
        let default = git.line(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).await.ok();
        let default = default.and_then(|name| Some(name.strip_prefix("origin/")?.to_owned()));
        let names: Vec<&str> =
            default.as_deref().into_iter().filter(|name| !MAIN_BRANCHES.contains(name)).chain(MAIN_BRANCHES).collect();
        let wanted: Vec<String> = names
            .iter()
            .flat_map(|name| [format!("refs/heads/{name}"), format!("refs/remotes/origin/{name}")])
            .collect();
        let mut arguments = vec!["for-each-ref", "--format=%(refname:short)"];
        arguments.extend(wanted.iter().map(String::as_str));
        let found = git.run(&arguments).await?;
        let found: HashSet<&str> = found.lines().collect();
        let mains = names.iter().flat_map(|name| [(*name).to_owned(), format!("origin/{name}")]);
        let mains = mains.filter(|name| found.contains(name.as_str())).collect();
        Ok(Self { git, worktrees, mains, default })
    }

    /// The name of the project, which is the folder of the first worktree and not that of a side one.
    pub fn name(&self) -> String {
        let first = self.worktrees.first().and_then(|worktree| worktree.path.file_name());
        let name = first.map_or_else(|| "project".into(), |name| name.to_string_lossy());
        name.trim_end_matches(".git").to_owned()
    }

    fn is_main(&self, branch: &str) -> bool {
        MAIN_BRANCHES.contains(&branch) || self.default.as_deref() == Some(branch)
    }

    /// Where the work that ends at `head` began: where it left `base`, or else the nearest main branch, because work may
    /// start from `develop`, and the local copy of a main branch may be old.
    pub async fn start(&self, head: &str, branch: Option<&str>, base: Option<&str>) -> Result<Start> {
        if let Some(base) = base {
            return self.start_from(base, head).await;
        }
        let mut nearest: Option<(usize, &str)> = None;
        if !branch.is_some_and(|branch| self.is_main(branch)) {
            for main in &self.mains {
                // Only the branch's own commits: it isn't nearer to a branch that was merged into it.
                let commits = self.count(main, head, &["--first-parent"]).await?;
                if nearest.is_none_or(|(least, _)| commits < least) && self.shared(main, head).await?.is_some() {
                    nearest = Some((commits, main));
                }
            }
        }
        match nearest {
            Some((commits, main)) if commits > 0 => self.start_from(main, head).await,
            _ => Ok(Start { base: None, commit: head.to_owned(), commits: 0 }),
        }
    }

    /// Where the work that ends at `head` left `base`.
    async fn start_from(&self, base: &str, head: &str) -> Result<Start> {
        let shared = self.shared(base, head).await?;
        let commit = shared.ok_or_else(|| Error::Git(format!("this work and {base} have no commit in common")))?;
        Ok(Start { base: Some(base.to_owned()), commit, commits: self.count(base, head, &[]).await? })
    }

    /// The last commit that two branches have in common. A branch such as `gh-pages` often has none.
    async fn shared(&self, base: &str, head: &str) -> Result<Option<String>> {
        let base = self.git.line(&["rev-parse", "--verify", "--end-of-options", &format!("{base}^{{commit}}")]).await?;
        match self.git.line(&["merge-base", &base, head]).await {
            Ok(commit) => Ok(Some(commit)),
            Err(Error::Git(_)) => Ok(None), // Both commits exist, so nothing else is wrong.
            Err(error) => Err(error),
        }
    }

    async fn count(&self, base: &str, head: &str, options: &[&str]) -> Result<usize> {
        let range = format!("{base}..{head}");
        let count = self.git.line(&[&["rev-list", "--count"], options, &["--end-of-options", &range]].concat()).await?;
        count.parse().map_err(|_| Error::Git(format!("it counted {count:?} commits")))
    }

    /// The branches a change can be compared with.
    pub async fn branches(&self) -> Result<Vec<String>> {
        let format = ["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)", "refs/heads"];
        let all = self.git.run(&format).await?;
        let others = all.lines().filter(|name| !self.mains.iter().any(|main| main == name)).map(str::to_owned);
        Ok(self.mains.iter().cloned().chain(others).collect())
    }

    /// Unfinished work, that of the folder `here` first and then the newest.
    pub async fn changes(&self, here: &Path) -> Result<Vec<FoundChange>> {
        let mut heads: Vec<(Source, String, Option<String>)> = Vec::new();
        for Worktree { path, head, branch } in &self.worktrees {
            let path = path.to_string_lossy().into_owned();
            heads.push((Source::Folder { path }, head.clone(), branch.clone()));
        }
        let checked_out: HashSet<&str> =
            self.worktrees.iter().filter_map(|worktree| worktree.branch.as_deref()).collect();
        for (name, head) in self.unmerged_branches().await? {
            if !checked_out.contains(name.as_str()) && !self.is_main(&name) {
                heads.push((Source::Branch { name: name.clone() }, head, Some(name)));
            }
        }

        let repository = Arc::new(self.clone());
        let places = Arc::new(Semaphore::new(AT_ONCE));
        let here = here.to_owned();
        let mut looking = JoinSet::new();
        for (source, head, branch) in heads {
            let (repository, places, here) = (Arc::clone(&repository), Arc::clone(&places), here.clone());
            looking.spawn(async move {
                let _place = places.acquire().await.expect("nothing closes the semaphore");
                let found = repository.look(source, &head, branch, &here).await;
                found.map(|found| (head, found))
            });
        }
        let mut found = Vec::new();
        for result in looking.join_all().await {
            let (head, change) = result?;
            if change.commits > 0 || change.uncommitted_files > 0 {
                found.push((head, change));
            }
        }
        Ok(sorted(found))
    }

    /// Branches with commits that no main branch has, the newest first.
    async fn unmerged_branches(&self) -> Result<Vec<(String, String)>> {
        let mut arguments = vec!["for-each-ref".to_owned(), "--sort=-committerdate".into()];
        arguments.push(format!("--count={MAX_BRANCHES}"));
        arguments.push("--format=%(objectname) %(refname:short)".into());
        arguments.extend(self.mains.iter().map(|main| format!("--no-merged={main}")));
        arguments.push("refs/heads".into());
        let output = self.git.run(&arguments.iter().map(String::as_str).collect::<Vec<_>>()).await?;
        let branches = output.lines().filter_map(|line| line.split_once(' '));
        Ok(branches.map(|(head, name)| (name.to_owned(), head.to_owned())).collect())
    }

    async fn look(&self, source: Source, head: &str, branch: Option<String>, here: &Path) -> Result<FoundChange> {
        let start = self.start(head, branch.as_deref(), None).await?;
        let committed = self.git.line(&["show", "-s", "--format=%ct", head]).await?.parse().unwrap_or_default();
        let (mut at, mut uncommitted_files, mut is_here) = (committed, 0, false);
        let mut name = branch.unwrap_or_default();
        if let Source::Folder { path } = &source {
            let folder = Path::new(path);
            is_here = here.starts_with(folder);
            if name.is_empty() {
                name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
            }
            let files = uncommitted(&self.git.at(folder)).await?;
            uncommitted_files = files.len();
            let newest = files.iter().filter_map(|file| {
                let changed = std::fs::symlink_metadata(folder.join(file)).ok()?.modified().ok()?;
                Some(changed.duration_since(UNIX_EPOCH).ok()?.as_secs())
            });
            at = newest.fold(at, u64::max);
        }
        Ok(FoundChange { source, name, base: start.base, commits: start.commits, uncommitted_files, at, here: is_here })
    }
}

/// Files in a checkout that differ from its last commit, also new ones.
pub(super) async fn uncommitted(git: &Git) -> Result<Vec<String>> {
    let status = ["status", "--porcelain", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=dirty"];
    let entries = git.list(&status).await?;
    Ok(entries.iter().filter_map(|entry| entry.get(3..)).map(str::to_owned).collect())
}

/// Shows a commit once: other tools give every helper a worktree of its own.
fn sorted(found: Vec<(String, FoundChange)>) -> Vec<FoundChange> {
    let mut clean: HashMap<String, FoundChange> = HashMap::new();
    let mut changes = Vec::new();
    for (head, change) in found {
        if change.uncommitted_files > 0 {
            changes.push(change);
            continue;
        }
        let rank = |change: &FoundChange| (change.here, change.at_a_branch());
        match clean.get(&head) {
            Some(other) if rank(other) >= rank(&change) => {}
            _ => {
                clean.insert(head, change);
            }
        }
    }
    changes.extend(clean.into_values());
    changes.sort_by(|a, b| (Reverse(a.here), Reverse(a.at), &a.name).cmp(&(Reverse(b.here), Reverse(b.at), &b.name)));
    changes
}

impl FoundChange {
    /// Whether it is named after a branch and not after a folder.
    fn at_a_branch(&self) -> bool {
        match &self.source {
            Source::Branch { .. } => true,
            Source::Folder { path } => Path::new(path).file_name().is_none_or(|folder| *folder != *self.name),
        }
    }
}

/// Reads `git worktree list --porcelain`. Leaves out worktrees whose folder is gone.
fn worktrees(list: &str) -> Vec<Worktree> {
    let mut found: Vec<Worktree> = Vec::new();
    for line in list.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            found.push(Worktree { path: value.into(), ..Worktree::default() });
        } else if let Some(last) = found.last_mut() {
            match key {
                "HEAD" => value.clone_into(&mut last.head),
                "branch" => last.branch = Some(value.trim_start_matches("refs/heads/").to_owned()),
                _ => {}
            }
        }
    }
    // A bare repository has no checkout, and a new one has no commit.
    found.retain(|worktree| worktree.head.chars().any(|digit| digit != '0') && worktree.path.is_dir());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, name: &str, uncommitted_files: usize, at: u64) -> (String, FoundChange) {
        let source = Source::Folder { path: path.into() };
        let change =
            FoundChange { source, name: name.into(), base: None, commits: 1, uncommitted_files, at, here: false };
        ("same".into(), change)
    }

    #[test]
    fn a_commit_in_many_worktrees_is_shown_once_with_its_branch() {
        let all = vec![found("/w/a1", "a1", 0, 5), found("/w/a2", "feature", 0, 5), found("/w/a3", "a3", 0, 5)];
        let names: Vec<String> = sorted(all).into_iter().map(|change| change.name).collect();
        assert_eq!(names, ["feature"]);
    }

    #[test]
    fn uncommitted_work_is_never_hidden_and_the_newest_comes_first() {
        let all = vec![found("/w/a1", "a1", 0, 5), found("/w/a2", "a2", 2, 7), found("/w/a3", "a3", 1, 9)];
        let names: Vec<String> = sorted(all).into_iter().map(|change| change.name).collect();
        assert_eq!(names, ["a3", "a2", "a1"]);
    }

    #[test]
    fn reads_the_list_of_worktrees() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().display();
        let list = format!(
            "worktree {path}\nHEAD abc\nbranch refs/heads/feat/x\n\nworktree {path}\nHEAD def\ndetached\n\n\
             worktree /gone/away\nHEAD 123\nprunable gone\n\nworktree {path}\nbare\n"
        );
        let found = worktrees(&list);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].head.as_str(), found[0].branch.as_deref()), ("abc", Some("feat/x")));
        assert_eq!(found[1].branch, None);
    }
}

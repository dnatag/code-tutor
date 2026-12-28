//! The folder for everything that the app keeps, and the way there from the two that it had until version 0.6.0.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::{fs, iter};

use serde::Serialize;
use ts_rs::TS;

/// Something from an older version that isn't in use now. The page says where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", content = "about", rename_all = "camelCase")]
#[ts(export)]
pub enum Leftover {
    /// There were two versions of a file. This is the one that isn't used.
    Kept(String),
    /// Something in this folder couldn't be moved.
    NotMoved { path: String, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub state: PathBuf,
    pub notes: PathBuf,
    pub leftovers: Vec<Leftover>,
}

impl Folders {
    /// The folders in `home`, with what is still in the old ones. Those stay untouched when another folder was chosen,
    /// as tests do.
    pub fn prepare(home: &Path, state: Option<PathBuf>, notes: Option<PathBuf>) -> Self {
        let mut leftovers = Vec::new();
        // The notes have a folder of their own, because agents may write there, and `agents.toml` has commands that the
        // app runs.
        let (state, notes) = if let Some(state) = state {
            let notes = notes.unwrap_or_else(|| state.join("notes"));
            (state, notes)
        } else {
            let state = moved(home, ".code-tutor-app", home.join(".know-why"), &mut leftovers);
            let notes = notes.unwrap_or_else(|| moved(home, ".code-tutor", state.join("notes"), &mut leftovers));
            (state, notes)
        };
        Self { state, notes, leftovers }
    }
}

/// The folder to use: `new`, with what was in the old one. When it can't be moved at all, the old one stays in use.
fn moved(home: &Path, old: &str, new: PathBuf, leftovers: &mut Vec<Leftover>) -> PathBuf {
    let old = home.join(old);
    if !new.exists() {
        // Version 0.6.1 also moved a link, and then a relative one leads nowhere.
        if let Ok(target) = fs::read_link(&new)
            && home.join(&target).is_dir()
        {
            return home.join(target);
        }
        if !old.exists() {
            return new;
        }
        // A relative link would lead nowhere from another folder.
        let stays = has_links(&old).unwrap_or(true) || rename(&old, &new).is_err();
        return if stays { old } else { new };
    }
    if old.exists()
        && let Err(error) = merge(&old, &new, leftovers)
    {
        leftovers.push(Leftover::NotMoved { path: old.display().to_string(), reason: error.to_string() });
    }
    new
}

fn has_links(folder: &Path) -> io::Result<bool> {
    if fs::symlink_metadata(folder)?.is_symlink() {
        return Ok(true);
    }
    for entry in fs::read_dir(folder)? {
        if entry?.file_type()?.is_symlink() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn rename(old: &Path, new: &Path) -> io::Result<()> {
    new.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::rename(old, new)
}

/// Moves what is in `old` to `new`, where something is already. Goes on after an error, and returns the first one.
fn merge(old: &Path, new: &Path, leftovers: &mut Vec<Leftover>) -> io::Result<()> {
    if fs::canonicalize(old)? == fs::canonicalize(new)? {
        return Ok(()); // One is a link to the other.
    }
    let kind = fs::symlink_metadata(old)?;
    if kind.is_symlink() {
        return Err(io::Error::other(format!("{} is a link", old.display())));
    }
    if !kind.is_dir() || !new.is_dir() {
        return choose(old, new, leftovers);
    }
    let mut result = Ok(());
    for entry in fs::read_dir(old)? {
        let entry = entry?;
        let (from, to) = (entry.path(), new.join(entry.file_name()));
        let free = matches!(fs::symlink_metadata(&to), Err(error) if error.kind() == ErrorKind::NotFound);
        let done = match (free, entry.file_type()?.is_symlink()) {
            (true, false) => fs::rename(&from, &to),
            _ => merge(&from, &to, leftovers),
        };
        result = result.and(done);
    }
    if fs::read_dir(old)?.next().is_none() {
        fs::remove_dir(old)?;
    }
    result
}

/// Uses the newer one of two files, and keeps the other beside it.
fn choose(old: &Path, new: &Path, leftovers: &mut Vec<Leftover>) -> io::Result<()> {
    let (before, now) = (fs::read(old)?, fs::read(new)?);
    // Nothing is lost with a file that the other one goes on from, such as notes with only their first line.
    if now.starts_with(&before) {
        return fs::remove_file(old);
    }
    if before.starts_with(&now) {
        return fs::rename(old, new);
    }
    let kept = if fs::metadata(old)?.modified()? > fs::metadata(new)?.modified()? {
        let kept = keep(new, new)?;
        fs::rename(old, new)?;
        kept
    } else {
        let kept = keep(old, new)?;
        fs::remove_file(old)?;
        kept
    };
    leftovers.push(Leftover::Kept(kept.display().to_string()));
    Ok(())
}

/// Gives a file a second name beside `place`, one that the app never reads or deletes. A link and not a new name,
/// because that never replaces a file.
pub(crate) fn keep(file: &Path, place: &Path) -> io::Result<PathBuf> {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    let ends = iter::once(".older".to_owned()).chain((2..).map(|number| format!(".older-{number}")));
    for end in ends {
        let kept = place.with_file_name(format!("{name}{end}"));
        match fs::hard_link(file, &kept) {
            Ok(()) => return Ok(kept),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    unreachable!("there is always another number")
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use tempfile::TempDir;

    use super::*;

    struct Home(TempDir);

    impl Home {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name.split('/').collect::<PathBuf>())
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.path(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        /// A file that was written some minutes ago.
        fn write_before(&self, minutes: u64, file: &str, text: &str) {
            self.write(file, text);
            let then = SystemTime::now() - Duration::from_secs(60 * minutes);
            fs::File::options().write(true).open(self.path(file)).unwrap().set_modified(then).unwrap();
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.path(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
        }

        fn prepare(&self) -> Folders {
            Folders::prepare(self.0.path(), None, None)
        }

        fn kept(&self, file: &str) -> Leftover {
            Leftover::Kept(self.path(file).display().to_string())
        }

        fn one(&self) -> Folders {
            Folders { state: self.path(".know-why"), notes: self.path(".know-why/notes"), leftovers: Vec::new() }
        }
    }

    #[test]
    fn both_old_folders_become_one() {
        let home = Home::new();
        assert_eq!(home.prepare(), home.one(), "there is nothing to move");
        assert!(!home.path(".know-why").exists());

        home.write(".code-tutor-app/agents.toml", "mine");
        home.write(".code-tutor/background.txt", "mine");
        for _ in 0..2 {
            assert_eq!(home.prepare(), home.one());
            for file in [".know-why/agents.toml", ".know-why/notes/background.txt"] {
                assert_eq!(home.read(file), "mine");
            }
            assert!(!home.path(".code-tutor").exists() && !home.path(".code-tutor-app").exists());
        }
    }

    #[test]
    fn notes_without_lessons_move_too() {
        let home = Home::new();
        home.write(".code-tutor/background.txt", "mine");
        home.prepare();
        assert_eq!(home.read(".know-why/notes/background.txt"), "mine");
    }

    #[test]
    fn a_folder_that_is_already_there_gets_what_it_lacks() {
        let home = Home::new();
        home.write(".know-why/changes/2/change.json", "new");
        home.write(".code-tutor-app/shop-1.v2.json", "old");
        home.write(".code-tutor-app/changes/1/change.json", "old");
        assert_eq!(home.prepare(), home.one());
        assert_eq!(home.read(".know-why/changes/2/change.json"), "new");
        assert_eq!(home.read(".know-why/shop-1.v2.json"), "old");
        assert_eq!(home.read(".know-why/changes/1/change.json"), "old");
        assert!(!home.path(".code-tutor-app").exists());
    }

    #[test]
    fn work_done_in_an_older_version_after_the_move_is_used() {
        let home = Home::new();
        home.write_before(9, ".know-why/shop-1.v2.json", "one lesson");
        home.write(".code-tutor-app/shop-1.v2.json", "two lessons");
        assert_eq!(home.prepare().leftovers, [home.kept(".know-why/shop-1.v2.json.older")]);
        assert_eq!(home.read(".know-why/shop-1.v2.json"), "two lessons");
        assert_eq!(home.read(".know-why/shop-1.v2.json.older"), "one lesson");
        assert!(!home.path(".code-tutor-app").exists(), "or it would bring back a course that is removed later");
        assert_eq!(home.prepare(), home.one(), "it is said once");
    }

    #[test]
    fn an_older_file_never_replaces_anything() {
        let home = Home::new();
        home.write(".know-why/agents.toml", "new");
        home.write(".know-why/agents.toml.older", "kept before");
        home.write_before(9, ".code-tutor-app/agents.toml", "old");
        assert_eq!(home.prepare().leftovers, [home.kept(".know-why/agents.toml.older-2")]);
        assert_eq!(home.read(".know-why/agents.toml"), "new");
        assert_eq!(home.read(".know-why/agents.toml.older"), "kept before");
        assert_eq!(home.read(".know-why/agents.toml.older-2"), "old");
    }

    #[test]
    fn new_notes_without_any_text_do_not_replace_the_real_ones() {
        let home = Home::new();
        for (real, empty) in [(".know-why/notes", ".code-tutor"), (".code-tutor", ".know-why/notes")] {
            home.write_before(9, &format!("{real}/shop.md"), "/a/shop\nAll about it");
            home.write(&format!("{empty}/shop.md"), "/a/shop\n");
            assert_eq!(home.prepare(), home.one());
            assert_eq!(home.read(".know-why/notes/shop.md"), "/a/shop\nAll about it");
            fs::remove_dir_all(home.path(".know-why")).unwrap();
        }
    }

    #[test]
    fn another_folder_leaves_the_learners_own_alone() {
        let home = Home::new();
        home.write(".code-tutor-app/agents.toml", "mine");
        home.write(".code-tutor/background.txt", "mine");
        let state = home.path("test");
        let folders = Folders::prepare(home.0.path(), Some(state.clone()), None);
        assert_eq!(folders, Folders { notes: state.join("notes"), state, leftovers: Vec::new() });
        assert!(home.path(".code-tutor-app/agents.toml").exists() && home.path(".code-tutor/background.txt").exists());
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt, symlink};

        use super::*;

        fn allow(folder: &Path, mode: u32) {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        }

        #[test]
        fn folders_that_cannot_be_moved_stay_in_use() {
            let home = Home::new();
            home.write(".code-tutor-app/agents.toml", "mine");
            home.write(".code-tutor/background.txt", "mine");
            allow(home.0.path(), 0o500);
            let folders = home.prepare();
            allow(home.0.path(), 0o700);
            assert_eq!([folders.state, folders.notes], [".code-tutor-app", ".code-tutor"].map(|name| home.path(name)));
        }

        #[test]
        fn says_what_could_not_be_moved() {
            let home = Home::new();
            home.write(".know-why/agents.toml", "new");
            home.write(".code-tutor-app/shop-1.v2.json", "old");
            allow(&home.path(".code-tutor-app"), 0o500);
            let folders = home.prepare();
            allow(&home.path(".code-tutor-app"), 0o700);
            let old = home.path(".code-tutor-app").display().to_string();
            assert!(matches!(&folders.leftovers[..], [Leftover::NotMoved { path, .. }] if *path == old));
            assert_eq!(home.read(".code-tutor-app/shop-1.v2.json"), "old");
        }

        #[test]
        fn a_relative_link_stays_where_it_leads_somewhere() {
            let home = Home::new();
            home.write("dotfiles/notes/background.txt", "mine");
            symlink("dotfiles/notes", home.path(".code-tutor")).unwrap();
            for _ in 0..2 {
                assert_eq!(home.prepare().notes, home.path(".code-tutor"));
            }
            fs::remove_file(home.path(".code-tutor")).unwrap();
            fs::create_dir(home.path(".code-tutor")).unwrap();
            symlink("../dotfiles/notes/background.txt", home.path(".code-tutor/background.txt")).unwrap();
            assert_eq!(home.prepare().notes, home.path(".code-tutor"));
            assert_eq!(home.read(".code-tutor/background.txt"), "mine");
        }

        #[test]
        fn finds_the_notes_whose_link_was_moved_by_0_6_1() {
            let home = Home::new();
            home.write("dotfiles/notes/background.txt", "mine");
            fs::create_dir(home.path(".know-why")).unwrap();
            symlink("dotfiles/notes", home.path(".know-why/notes")).unwrap();
            assert_eq!(home.prepare().notes, home.path("dotfiles/notes"));
        }

        #[test]
        fn a_link_from_one_folder_to_the_other_loses_nothing() {
            for (real, link) in [(".know-why", ".code-tutor-app"), (".code-tutor-app", ".know-why")] {
                let home = Home::new();
                home.write(&format!("{real}/shop-1.v2.json"), "mine");
                symlink(real, home.path(link)).unwrap();
                assert_eq!(home.prepare(), home.one());
                assert_eq!(home.read(".know-why/shop-1.v2.json"), "mine");
            }
        }
    }
}

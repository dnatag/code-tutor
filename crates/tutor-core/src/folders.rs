//! The folder for everything that the app keeps, and the way there from the two that it had until version 0.6.0.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::store::EXTENSION;

/// Something from an older version that isn't in use now. The page says where it is, at every start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", content = "about", rename_all = "camelCase")]
#[ts(export)]
pub enum Leftover {
    /// There are two versions of a file. This is the one that isn't used.
    Unused(String),
    /// A link that can't be moved, or that leads nowhere.
    Link(String),
    /// Something in this folder couldn't be moved.
    NotMoved { path: String, reason: String },
}

impl Leftover {
    pub(crate) fn unused(path: &Path) -> Self {
        Self::Unused(path.display().to_string())
    }

    fn link(path: &Path) -> Self {
        Self::Link(path.display().to_string())
    }

    pub(crate) fn not_moved(path: &Path, reason: impl ToString) -> Self {
        Self::NotMoved { path: path.display().to_string(), reason: reason.to_string() }
    }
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
        if let Some(state) = state {
            let notes = notes.unwrap_or_else(|| state.join("notes"));
            return Self { state, notes, leftovers };
        }
        let state = moved(home.join(".code-tutor-app"), home.join(".know-why"), Holds::Courses, &mut leftovers);
        let notes = notes.unwrap_or_else(|| {
            let (old, mut new) = (home.join(".code-tutor"), state.join("notes"));
            // Version 0.6.1 also moved a link, and then a relative one leads nowhere.
            if let Ok(target) = fs::read_link(&new)
                && !new.exists()
                && home.join(&target).is_dir()
            {
                new = home.join(target);
            }
            let notes = if leads_nowhere(&old) {
                leftovers.push(Leftover::link(&old));
                new
            } else if !new.exists() && has_links(&old) {
                old // They go one folder deeper, where a relative link would lead nowhere.
            } else {
                moved(old, new, Holds::Notes, &mut leftovers)
            };
            // Links that version 0.6.1 moved.
            leftovers.extend(inside(&notes).filter(|path| leads_nowhere(path)).map(|path| Leftover::link(&path)));
            notes
        });
        Self { state, notes, leftovers }
    }
}

/// What a folder has, which decides about a file that is in both the old and the new one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    Courses,
    Notes,
    /// A folder inside another one, such as the copy of a change.
    Other,
}

/// The folder to use: `new`, with what was in `old`. When that can't be moved at all, `old` stays in use.
fn moved(old: PathBuf, new: PathBuf, holds: Holds, leftovers: &mut Vec<Leftover>) -> PathBuf {
    if is_free(&old) {
        return new;
    }
    if !new.exists() {
        // Another copy of the app may have moved it a moment ago.
        return if rename(&old, &new).is_ok() || new.exists() { new } else { old };
    }
    if let Err(error) = merge(&old, &new, holds, leftovers)
        && !is_free(&old)
    {
        leftovers.push(Leftover::not_moved(&old, error));
    }
    new
}

fn is_free(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == ErrorKind::NotFound)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|info| info.is_symlink())
}

fn leads_nowhere(path: &Path) -> bool {
    is_link(path) && !path.exists()
}

/// What is directly in a folder. Nothing when it can't be read, which is reported when something needs it.
fn inside(folder: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path())
}

fn has_links(folder: &Path) -> bool {
    is_link(folder) || inside(folder).any(|path| is_link(&path))
}

fn rename(old: &Path, new: &Path) -> io::Result<()> {
    new.parent().map_or(Ok(()), fs::create_dir_all)?;
    fs::rename(old, new)
}

/// Moves what the folder `new` lacks. Goes on after an error, and returns the first one.
fn merge(old: &Path, new: &Path, holds: Holds, leftovers: &mut Vec<Leftover>) -> io::Result<()> {
    if fs::canonicalize(old)? == fs::canonicalize(new)? {
        return Ok(()); // One is a link to the other.
    }
    if is_link(old) {
        leftovers.push(Leftover::link(old));
        return Ok(());
    }
    let mut result = Ok(());
    for entry in fs::read_dir(old)? {
        let entry = entry?;
        let (from, to) = (entry.path(), new.join(entry.file_name()));
        let done = if is_link(&from) {
            leftovers.push(Leftover::link(&from));
            Ok(())
        } else if is_free(&to) {
            fs::rename(&from, &to)
        } else if from.is_dir() && to.is_dir() {
            merge(&from, &to, Holds::Other, leftovers)
        } else {
            settle(&from, &to, holds, leftovers)
        };
        result = result.and(done);
    }
    if fs::read_dir(old)?.next().is_none() {
        fs::remove_dir(old)?;
    }
    result
}

/// For something that is in both folders. The one in the new folder stays in use, and the other stays where it is.
fn settle(from: &Path, to: &Path, holds: Holds, leftovers: &mut Vec<Leftover>) -> io::Result<()> {
    if from.ends_with(".DS_Store") {
        return Ok(()); // From the Finder, which makes one wherever somebody looks.
    }
    if from.is_file() && to.is_file() {
        let (before, now) = (fs::read(from)?, fs::read(to)?);
        let is_notes = holds == Holds::Notes;
        if before == now || (is_notes && says_nothing(&before)) {
            return fs::remove_file(from);
        }
        if is_notes && says_nothing(&now) {
            return fs::rename(from, to);
        }
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        if holds == Holds::Courses
            && let Some(name) = name.strip_suffix(EXTENSION)
        {
            // `Store::settle` knows which course has more in it.
            let free = first_free(|number| to.with_file_name(format!("{name}-{number}{EXTENSION}")));
            return fs::rename(from, free);
        }
    }
    leftovers.push(Leftover::unused(from));
    Ok(())
}

/// Whether notes have only their first line, the project's folder. The app makes those, and makes
/// one again when it is gone.
fn says_nothing(text: &[u8]) -> bool {
    let text = String::from_utf8_lossy(text);
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    first.contains(['/', '\\']) && rest.trim().is_empty()
}

/// The first of these names that nothing has, counted from 2.
pub(crate) fn first_free(name: impl Fn(usize) -> PathBuf) -> PathBuf {
    (2..).map(name).find(|path| is_free(path)).expect("there is always another number")
}

#[cfg(test)]
mod tests {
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

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.path(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
        }

        fn prepare(&self) -> Folders {
            Folders::prepare(self.0.path(), None, None)
        }

        fn unused(&self, file: &str) -> Leftover {
            Leftover::unused(&self.path(file))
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
    fn an_old_file_replaces_nothing_and_is_named_at_every_start() {
        let home = Home::new();
        home.write(".know-why/agents.toml", "new");
        home.write(".know-why/notes/shop.md", "/a/shop\nNew");
        home.write(".code-tutor-app/agents.toml", "old");
        home.write(".code-tutor/shop.md", "/b/shop\nOld");
        for _ in 0..2 {
            let unused = [".code-tutor-app/agents.toml", ".code-tutor/shop.md"].map(|file| home.unused(file));
            assert_eq!(home.prepare().leftovers, unused);
            assert_eq!(home.read(".know-why/agents.toml"), "new");
            assert_eq!(home.read(".know-why/notes/shop.md"), "/a/shop\nNew");
            assert_eq!(home.read(".code-tutor-app/agents.toml"), "old");
            assert_eq!(home.read(".code-tutor/shop.md"), "/b/shop\nOld");
        }
    }

    #[test]
    fn both_versions_of_a_course_come_to_the_new_folder() {
        let home = Home::new();
        home.write(".know-why/shop-1.v2.json", "new");
        home.write(".know-why/shop-1-2.v2.json", "another");
        home.write(".code-tutor-app/shop-1.v2.json", "old");
        assert_eq!(home.prepare(), home.one());
        assert_eq!(home.read(".know-why/shop-1.v2.json"), "new");
        assert_eq!(home.read(".know-why/shop-1-2.v2.json"), "another");
        assert_eq!(home.read(".know-why/shop-1-3.v2.json"), "old");
        assert!(!home.path(".code-tutor-app").exists(), "or it would bring back a course that is removed later");
    }

    #[test]
    fn notes_without_any_text_give_way_to_real_ones() {
        for (real, empty) in [(".know-why/notes", ".code-tutor"), (".code-tutor", ".know-why/notes")] {
            let home = Home::new();
            home.write(&format!("{real}/shop.md"), "# /a/shop\r\nAll about it");
            home.write(&format!("{empty}/shop.md"), "/a/shop\n");
            assert_eq!(home.prepare(), home.one());
            assert_eq!(home.read(".know-why/notes/shop.md"), "# /a/shop\r\nAll about it");
            assert!(!home.path(".code-tutor").exists());
        }
    }

    #[test]
    fn only_notes_give_way_to_others() {
        let home = Home::new();
        home.write(".know-why/language.txt", "a/b\n");
        home.write(".code-tutor-app/language.txt", "a/b\nmore");
        assert_eq!(home.prepare().leftovers, [home.unused(".code-tutor-app/language.txt")]);
        assert_eq!(home.read(".know-why/language.txt"), "a/b\n");
    }

    #[test]
    fn a_change_never_gets_a_second_course() {
        let home = Home::new();
        home.write(".know-why/changes/1/shop-1.v2.json", "new");
        home.write(".code-tutor-app/changes/1/shop-1.v2.json", "old");
        let unused = home.unused(".code-tutor-app/changes/1/shop-1.v2.json");
        assert_eq!(home.prepare().leftovers, [unused], "its folder is read as one course");
        assert_eq!(fs::read_dir(home.path(".know-why/changes/1")).unwrap().count(), 1);
    }

    #[test]
    fn a_file_and_a_folder_with_the_same_name_both_stay() {
        let home = Home::new();
        home.write(".know-why/changes", "a file");
        home.write(".code-tutor-app/changes/1/change.json", "old");
        assert_eq!(home.prepare().leftovers, [home.unused(".code-tutor-app/changes")]);
        assert_eq!(home.read(".know-why/changes"), "a file");
        assert_eq!(home.read(".code-tutor-app/changes/1/change.json"), "old");
    }

    #[test]
    fn says_nothing_about_files_of_the_finder() {
        let home = Home::new();
        home.write(".know-why/.DS_Store", "new");
        home.write(".code-tutor-app/.DS_Store", "old");
        assert_eq!(home.prepare(), home.one());
    }

    #[test]
    fn two_copies_of_the_app_can_start_together() {
        for _ in 0..50 {
            let home = Home::new();
            home.write(".code-tutor-app/agents.toml", "mine");
            home.write(".code-tutor/background.txt", "mine");
            let start = std::sync::Barrier::new(2);
            std::thread::scope(|scope| {
                for _ in 0..2 {
                    scope.spawn(|| {
                        start.wait();
                        assert_eq!(home.prepare(), home.one());
                    });
                }
            });
            assert_eq!(home.read(".know-why/notes/background.txt"), "mine");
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

        fn is_not_moved(leftovers: &[Leftover], old: &Path) -> bool {
            let old = old.display().to_string();
            matches!(leftovers, [Leftover::NotMoved { path, .. }] if *path == old)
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
            assert!(is_not_moved(&folders.leftovers, &home.path(".code-tutor-app")), "{folders:?}");
            assert_eq!(home.read(".code-tutor-app/shop-1.v2.json"), "old");
        }

        #[test]
        fn notes_with_a_link_stay_where_it_leads_somewhere() {
            let home = Home::new();
            home.write("dotfiles/notes/background.txt", "mine");
            symlink("dotfiles/notes", home.path(".code-tutor")).unwrap();
            for _ in 0..2 {
                assert_eq!(home.prepare().notes, home.path(".code-tutor"));
            }

            let home = Home::new();
            home.write("dotfiles/background.txt", "mine");
            fs::create_dir(home.path(".code-tutor")).unwrap();
            symlink("../dotfiles/background.txt", home.path(".code-tutor/background.txt")).unwrap();
            assert_eq!(home.prepare().notes, home.path(".code-tutor"));
            assert_eq!(home.read(".code-tutor/background.txt"), "mine");
        }

        #[test]
        fn a_linked_folder_with_courses_moves() {
            let home = Home::new();
            home.write("dotfiles/app/shop-1.v2.json", "mine");
            symlink("dotfiles/app", home.path(".code-tutor-app")).unwrap();
            assert_eq!(home.prepare(), home.one());
            assert_eq!(home.read(".know-why/shop-1.v2.json"), "mine");
        }

        #[test]
        fn notes_whose_link_was_moved_by_0_6_1_get_those_written_since() {
            let home = Home::new();
            home.write("dotfiles/notes/background.txt", "mine");
            home.write(".code-tutor/shop.md", "/a/shop\nLater");
            fs::create_dir(home.path(".know-why")).unwrap();
            symlink("dotfiles/notes", home.path(".know-why/notes")).unwrap();
            assert_eq!(home.prepare(), Folders { notes: home.path("dotfiles/notes"), ..home.one() });
            assert_eq!(home.read("dotfiles/notes/shop.md"), "/a/shop\nLater");
        }

        #[test]
        fn says_when_the_notes_were_in_the_folder_that_moved() {
            let home = Home::new();
            home.write(".code-tutor-app/my-notes/background.txt", "mine");
            symlink(".code-tutor-app/my-notes", home.path(".code-tutor")).unwrap();
            let folders = home.prepare();
            assert_eq!(folders.leftovers, [Leftover::link(&home.path(".code-tutor"))]);
            assert_eq!(folders.notes, home.path(".know-why/notes"), "projects can be opened");
        }

        #[test]
        fn says_which_links_lead_nowhere_since_0_6_1() {
            let home = Home::new();
            home.write("dotfiles/shop.md", "mine");
            fs::create_dir_all(home.path(".know-why/notes")).unwrap();
            symlink("../dotfiles/shop.md", home.path(".know-why/notes/shop.md")).unwrap();
            assert_eq!(home.prepare().leftovers, [Leftover::link(&home.path(".know-why/notes/shop.md"))]);
        }

        #[test]
        fn a_link_is_never_moved_into_a_folder_that_is_already_there() {
            let home = Home::new();
            home.write("dotfiles/shop.md", "mine");
            home.write(".know-why/notes/background.txt", "mine");
            fs::create_dir(home.path(".code-tutor")).unwrap();
            symlink("../dotfiles/shop.md", home.path(".code-tutor/shop.md")).unwrap();
            assert_eq!(home.prepare().leftovers, [Leftover::link(&home.path(".code-tutor/shop.md"))]);
            assert_eq!(home.read(".code-tutor/shop.md"), "mine");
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

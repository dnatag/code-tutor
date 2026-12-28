//! Every course on this computer: listing them, removing one, and finding one again whose project has moved.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use percent_encoding::{AsciiSet, CONTROLS, percent_encode};
use serde::Serialize;
use ts_rs::TS;

use crate::project::with_slashes;
use crate::store::{SaveFile, Saved, Speaker, Store};
use crate::{Error, Leftover, Profile, Project, Result, notes, profile};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Course {
    pub name: String,
    pub root: String,
    pub missing: bool,
    /// Empty when the project was opened and the course never started.
    pub lessons: Vec<CourseLesson>,
    /// The place in `lessons` of the one that was opened last.
    pub reading: Option<usize>,
    /// In seconds since 1970.
    #[ts(type = "number")]
    pub used_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CourseLesson {
    /// Empty until the agent has given the course.
    pub title: String,
    /// Why this is worth a lesson. May be empty.
    pub why: String,
    pub done: bool,
}

/// The courses, together with the notes that agents keep about them. No project may be open while it changes one.
#[derive(Debug, Clone)]
pub struct Library {
    store: Store,
    notes: PathBuf,
}

impl Library {
    pub fn new(store: Store, notes: PathBuf) -> Self {
        Self { store, notes }
    }

    /// For the start of the app, before a project is open: leaves one course for each project. Returns the others.
    pub async fn settle(&self) -> Result<Vec<Leftover>> {
        let kept = self.store.settle().await?;
        Ok(kept.into_iter().map(|path| Leftover::Kept(path.display().to_string())).collect())
    }

    /// Every course, last used first.
    pub async fn courses(&self) -> Result<Vec<Course>> {
        let mut courses = Vec::new();
        for file in self.store.files().await? {
            let Ok(mut saved) = file.load().await else { continue };
            let Ok(used) = file.modified().await else { continue };
            saved.restore();
            courses.push(Course {
                name: name_of(&saved.root),
                root: saved.root.to_string_lossy().into_owned(),
                missing: !saved.root.is_dir(),
                reading: saved.course.iter().position(|lesson| Some(&lesson.id) == saved.reading.as_ref()),
                lessons: saved
                    .course
                    .into_iter()
                    .map(|lesson| CourseLesson { title: lesson.title, why: lesson.why, done: lesson.done })
                    .collect(),
                used_at: used.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()),
            });
        }
        courses.sort_by(|a, b| b.used_at.cmp(&a.used_at).then_with(|| a.root.cmp(&b.root)));
        Ok(courses)
    }

    /// Takes a course off the list. [`Self::bring_back`] undoes it until [`Self::forget_removed`].
    pub async fn remove(&self, root: &Path) -> Result<()> {
        self.course_at(root).await?.0.set_aside().await
    }

    pub async fn bring_back(&self, root: &Path) -> Result<()> {
        if self.has_course(root).await? {
            return Err(Error::HasCourse(name_of(root)));
        }
        match self.removed_at(root).await? {
            Some(file) => file.bring_back().await,
            None => Err(Error::NoCourse(name_of(root))),
        }
    }

    /// Deletes what was removed, with its notes. From then on, those projects start afresh.
    pub async fn forget_removed(&self) -> Result<()> {
        for file in self.store.set_aside().await? {
            self.forget(file).await?;
        }
        Ok(())
    }

    async fn forget(&self, removed: SaveFile) -> Result<()> {
        // A file that can't be read doesn't say whose notes to clear.
        if let Ok(saved) = removed.load().await
            && !self.has_course(&saved.root).await?
        {
            notes::forget(&self.notes, &name_of(&saved.root), &saved.root).await?;
        }
        removed.delete().await
    }

    /// Whether [`Self::move_course`] can do this. Returns the project in its new folder.
    pub async fn check_move(&self, from: &Path, to: &Path) -> Result<Project> {
        let project = Project::open(to)?;
        self.course_at(from).await?;
        if project.root() != from && self.has_course(project.root()).await? {
            return Err(Error::HasCourse(project.name()));
        }
        Ok(project)
    }

    /// Continues the course of a project whose folder is now at `to`. Links in what was said lead there too.
    pub async fn move_course(&self, from: &Path, to: &Path) -> Result<()> {
        let project = self.check_move(from, to).await?;
        let (file, mut saved) = self.course_at(from).await?;
        if project.root() == saved.root {
            return Ok(());
        }
        if let Some(removed) = self.removed_at(project.root()).await? {
            self.forget(removed).await?;
        }
        saved.move_to(project.root());
        let old = notes::find(&self.notes, &name_of(from), from).await?;
        let new = notes::file_for(&self.notes, &project).await?;
        // They are the same when the old folder is now a link to the new one.
        let old = old.filter(|old| *old != new);
        if let Some(old) = &old {
            notes::add(old, &new, |text| moved(text, from, project.root())).await?;
        }
        file.save(&saved).await?;
        match old {
            Some(old) => notes::clear(&old, from).await,
            None => Ok(()),
        }
    }

    /// What the learner knows. It holds for every course.
    pub async fn profile(&self) -> Result<Profile> {
        profile::read(&self.notes).await
    }

    pub async fn use_profile(&self, profile: &Profile) -> Result<Profile> {
        profile::write(&self.notes, profile).await
    }

    async fn removed_at(&self, root: &Path) -> Result<Option<SaveFile>> {
        for file in self.store.set_aside().await? {
            if file.load().await.is_ok_and(|saved| saved.root == root) {
                return Ok(Some(file));
            }
        }
        Ok(None)
    }

    async fn has_course(&self, root: &Path) -> Result<bool> {
        match self.course_at(root).await {
            Ok(_) => Ok(true),
            Err(Error::NoCourse(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn course_at(&self, root: &Path) -> Result<(SaveFile, Saved)> {
        for file in self.store.files().await? {
            if let Ok(saved) = file.load().await
                && saved.root == root
            {
                return Ok((file, saved));
            }
        }
        Err(Error::NoCourse(name_of(root)))
    }
}

impl Saved {
    /// Goes on with the project in another folder. Links in what was said lead there too.
    pub(crate) fn move_to(&mut self, root: &Path) {
        self.restore();
        self.forget_sessions(); // They know only the old folder.
        let from = std::mem::replace(&mut self.root, root.to_owned());
        for message in self.talks.iter_mut().flat_map(|talk| &mut talk.messages) {
            if message.from == Speaker::Tutor {
                message.text = moved(&message.text, &from, root);
            }
        }
    }
}

fn name_of(root: &Path) -> String {
    root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().into_owned()
}

const IN_LINKS: AsciiSet = CONTROLS.add(b' ');

/// Replaces the folder at the start of every path. Agents write it with either slash, and in links often with `%20`
/// for a space or `%C3%A9` for an é. A link in Markdown ends at a space, so the new folder gets those there too.
fn moved(text: &str, from: &Path, to: &Path) -> String {
    let escape = |path: &str| path.replace(' ', "%20");
    let (from, to) = (with_slashes(from), with_slashes(to));
    let windows = from.replace('/', "\\");
    // Also with both kinds of slash, when somebody added a path in the project to its folder.
    let encoded = percent_encode(from.as_bytes(), &IN_LINKS);
    let forms = [
        format!("{from}/"),
        format!("{}/", escape(&from)),
        format!("{encoded}/"),
        format!("{windows}\\"),
        format!("{windows}/"),
    ];
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    // In one pass, because the new folder may be inside the old one.
    while let Some((at, form)) = forms.iter().filter_map(|form| Some((rest.find(form.as_str())?, form))).min() {
        result.push_str(&rest[..at]);
        if result.ends_with(char::is_alphanumeric) {
            result.push_str(form); // The end of a longer path.
        } else {
            result.push_str(&if result.ends_with("](") { escape(&to) } else { to.clone() });
            result.push('/');
        }
        rest = &rest[at + form.len()..];
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_follow_a_project_that_moved() {
        let moved = |text: &str| moved(text, Path::new("/a/my shop"), Path::new("/b/shop"));
        assert_eq!(moved("[x](/a/my%20shop/lib.rs:2) in /a/my shop/lib.rs"), "[x](/b/shop/lib.rs:2) in /b/shop/lib.rs");
        assert_eq!(moved("/a/my shop-old/lib.rs"), "/a/my shop-old/lib.rs");
        assert_eq!(moved("/x/a/my shop/lib.rs"), "/x/a/my shop/lib.rs");
    }

    #[test]
    fn links_with_encoded_letters_follow_too() {
        let moved = |text: &str| moved(text, Path::new("/home/josé/my app"), Path::new("/b/app"));
        assert_eq!(moved("[x](/home/jos%C3%A9/my%20app/lib.rs:2)"), "[x](/b/app/lib.rs:2)");
        assert_eq!(moved("[x](/home/josé/my%20app/lib.rs:2)"), "[x](/b/app/lib.rs:2)");
    }

    #[test]
    fn links_stay_links_in_a_folder_with_a_space() {
        let to = Path::new("/a/shop/my shop");
        let text = moved("[x](/a/shop/lib.rs:2) in `/a/shop/lib.rs`", Path::new("/a/shop"), to);
        assert_eq!(text, "[x](/a/shop/my%20shop/lib.rs:2) in `/a/shop/my shop/lib.rs`");
        assert_eq!(moved("(C:\\shop\\src\\a.rs)", Path::new("C:/shop"), Path::new("D:/shop")), "(D:/shop/src\\a.rs)");
        assert_eq!(moved("C:\\shop/src/a.rs", Path::new("C:/shop"), Path::new("D:/shop")), "D:/shop/src/a.rs");
    }
}

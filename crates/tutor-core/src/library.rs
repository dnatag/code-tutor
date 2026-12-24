//! Every course on this computer: listing them, removing one, and finding one again whose project has moved.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use ts_rs::TS;

use crate::project::with_slashes;
use crate::store::{SaveFile, Saved, Speaker, Store};
use crate::{Error, Project, Result, background, notes};

/// A course, as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Course {
    /// The name of the project's folder.
    pub name: String,
    pub root: String,
    /// Whether the folder is no longer there.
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

    /// Every course, last used first.
    pub async fn courses(&self) -> Result<Vec<Course>> {
        let mut courses = Vec::new();
        for file in self.store.files().await? {
            // One broken file must not hide the other courses. Opening that project reports it.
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
        self.forget_removed().await?;
        self.course_at(root).await?.0.set_aside().await
    }

    /// Undoes the last removal.
    pub async fn bring_back(&self) -> Result<()> {
        for file in self.store.set_aside().await? {
            file.bring_back().await?;
        }
        Ok(())
    }

    /// Deletes what was removed, with its notes. From then on, that project starts afresh.
    pub async fn forget_removed(&self) -> Result<()> {
        for file in self.store.set_aside().await? {
            // A file that can't be read doesn't say whose notes to clear.
            if let Ok(saved) = file.load().await {
                notes::forget(&self.notes, &name_of(&saved.root), &saved.root).await?;
            }
            file.delete().await?;
        }
        Ok(())
    }

    /// Continues the course of a project whose folder is now at `to`. Links in what was said lead there too.
    pub async fn move_course(&self, from: &Path, to: &Path) -> Result<()> {
        let project = Project::open(to)?;
        let (file, mut saved) = self.course_at(from).await?;
        if project.root() == saved.root {
            return Ok(());
        }
        if self.course_at(project.root()).await.is_ok() {
            return Err(Error::HasCourse(project.name()));
        }
        saved.restore();
        for talk in &mut saved.talks {
            // An agent's own session knows only the old folder. A new one gets the transcript.
            (talk.agent, talk.session) = (None, None);
            for message in talk.messages.iter_mut().filter(|message| message.from == Speaker::Tutor) {
                message.text = moved(&message.text, from, project.root());
            }
        }
        saved.root = project.root().to_owned();
        if let Some(old) = notes::find(&self.notes, &name_of(from), from).await? {
            let new = notes::file_for(&self.notes, &project).await?;
            let text = tokio::fs::read_to_string(&old).await.map_err(Error::io("read the course notes"))?;
            let text = moved(&text, from, project.root());
            // The first line says whose notes they are, however the agent wrote it.
            let rest = text.split_once('\n').map_or("", |(_, rest)| rest);
            let text = format!("{}\n{rest}", project.root().display());
            tokio::fs::write(&new, text).await.map_err(Error::io("move the course notes"))?;
        }
        file.save(&saved).await
    }

    /// What the learner knows. It holds for every course.
    pub async fn background(&self) -> Result<String> {
        background::read(&self.notes).await
    }

    pub async fn use_background(&self, text: &str) -> Result<String> {
        background::write(&self.notes, text).await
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

fn name_of(root: &Path) -> String {
    root.file_name().unwrap_or(root.as_os_str()).to_string_lossy().into_owned()
}

/// Replaces the folder at the start of every path. Links may have their spaces written as `%20`.
fn moved(text: &str, from: &Path, to: &Path) -> String {
    let (from, to) = (with_slashes(from), with_slashes(to));
    let text = text.replace(&format!("{from}/"), &format!("{to}/"));
    let escape = |path: &str| path.replace(' ', "%20");
    if !from.contains(' ') {
        return text;
    }
    text.replace(&format!("{}/", escape(&from)), &format!("{}/", escape(&to)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_follow_a_project_that_moved() {
        let moved = |text: &str| moved(text, Path::new("/a/my shop"), Path::new("/b/shop"));
        assert_eq!(moved("[x](/a/my%20shop/lib.rs:2) in /a/my shop/lib.rs"), "[x](/b/shop/lib.rs:2) in /b/shop/lib.rs");
        assert_eq!(moved("/a/my shop-old/lib.rs"), "/a/my shop-old/lib.rs");
    }
}

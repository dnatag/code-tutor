//! Writing a lesson, or the whole course, again. What was there stays in the saved file until the new text is
//! complete, so that a failure, a click on Stop or a crash brings it back.

use serde::{Deserialize, Serialize};

use super::{FIRST_CHANGE_MESSAGE, FIRST_MESSAGE, State, Tutor};
use crate::course::{FIRST_LESSON, Planned};
use crate::store::{Saved, Talk};
use crate::{Error, Result, prompt};

/// What a rebuild replaces.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Replaced {
    /// The lesson being written. When it is complete, the rest of this isn't needed any more.
    pub lesson: String,
    done: bool,
    /// Set when the whole course is replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Vec<Planned>>,
    talks: Vec<Talk>,
}

impl Saved {
    /// Brings back what a rebuild was replacing. Questions asked meanwhile stay.
    pub(super) fn restore(&mut self) {
        let Some(Replaced { lesson, done, course, talks }) = self.replaced.take() else { return };
        let whole = course.is_some();
        self.talks.retain(|talk| talk.lines.is_some() || (!whole && talk.id != lesson));
        // First, because the transcript that a new session gets is in this order.
        self.talks.splice(0..0, talks);
        if let Some(course) = course {
            self.course = course;
        }
        for planned in self.course.iter_mut().filter(|planned| planned.id == lesson) {
            planned.done = done;
        }
    }
}

impl State {
    /// Puts an empty lesson in place of the old one, or of the whole course, and returns the request for it.
    fn begin_again(&mut self, id: &str, whole: bool) -> Result<String> {
        let at = self.saved.course.iter().position(|lesson| lesson.id == id).ok_or(Error::NoLesson)?;
        let goes = |talk: &Talk| whole || talk.id == id || (talk.lines.is_some() && talk.lesson.as_deref() == Some(id));
        let busy = self.saved.talks.iter().any(|talk| goes(talk) && self.turns.contains_key(&talk.id));
        if busy || self.saved.replaced.is_some() {
            return Err(Error::StillAnswering);
        }
        let done = self.saved.course[at].done;
        let talks = self.saved.talks.extract_if(.., |talk| goes(talk)).collect();
        let fresh = || vec![Planned::new(FIRST_LESSON, "")];
        let course = whole.then(|| std::mem::replace(&mut self.saved.course, fresh()));
        self.saved.replaced = Some(Replaced { lesson: id.to_owned(), done, course, talks });
        let lesson = &mut self.saved.course[at];
        (lesson.done, lesson.prepared) = (false, false);
        self.saved.reading = Some(id.to_owned());
        if self.one_lesson || lesson.title.is_empty() {
            let request = if self.one_lesson { FIRST_CHANGE_MESSAGE } else { FIRST_MESSAGE }.to_owned();
            self.saved.talks.push(Talk { id: id.to_owned(), ..Talk::default() });
            self.begin(id, request.clone())?;
            return Ok(request);
        }
        Ok(prompt::again(&self.begin_lesson(at)))
    }
}

impl Tutor {
    /// Writes a lesson again from the code as it is now, without its conversation and the questions asked in it.
    pub async fn rebuild_lesson(&self, id: &str) -> Result<()> {
        self.rebuild(id, false).await
    }

    /// Starts the course again from the first lesson. The learner's background stays.
    pub async fn rebuild_course(&self) -> Result<()> {
        if self.shared.state().is_answering_learner() {
            return Err(Error::StillAnswering);
        }
        self.shared.stop_ahead().await?;
        let begun = self.rebuild(FIRST_LESSON, true).await;
        if begun.is_err() {
            self.shared.work_ahead();
        }
        begun
    }

    async fn rebuild(&self, id: &str, whole: bool) -> Result<()> {
        let request = self.shared.state().begin_again(id, whole)?;
        let begun = self.answer(id, request).await;
        if begun.is_err() {
            self.shared.state().saved.restore();
        }
        begun
    }
}

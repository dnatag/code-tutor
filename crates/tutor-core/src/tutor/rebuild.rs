//! Writing a lesson, or the whole course, again. What was there stays in the saved file until the new text is
//! complete, so that a failure, a click on Stop or a crash brings it back.

use serde::{Deserialize, Serialize};

use super::{FIRST_CHANGE_MESSAGE, FIRST_MESSAGE, State, Tutor};
use crate::course::{FIRST_LESSON, Idea, Offer, Planned};
use crate::language::Language;
use crate::store::{Saved, Talk};
use crate::{Error, Message, Result, Speaker, prompt};

/// What a rebuild replaces.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Replaced {
    /// The lesson being written. When it is complete, the rest of this isn't needed any more.
    pub lesson: Planned,
    /// Set when the whole course is replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Vec<Planned>>,
    /// What belongs to a whole course: the lessons that could be added, the ideas, and whether it was planned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    offers: Vec<Offer>,
    /// The same in files from before they could be added. [`Saved::upgrade`] empties it.
    #[serde(default, skip_serializing)]
    left_out: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ideas: Vec<Idea>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planned: Option<bool>,
    /// The language before, when the new one may be another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<Language>,
    /// The lesson that was open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reading: Option<String>,
    talks: Vec<Talk>,
    /// Where the talks were, so that they come back to the same place.
    at: usize,
}

impl Replaced {
    pub(crate) fn upgrade(&mut self) {
        self.offers.extend(self.left_out.drain(..).map(|part| part.as_str().into()));
        if let Some(course) = &self.course {
            self.planned.get_or_insert(course.len() > 1 || !self.offers.is_empty());
        }
    }
}

impl Saved {
    /// Brings back what a rebuild was replacing. Questions asked meanwhile stay.
    pub(crate) fn restore(&mut self) {
        let Some(replaced) = self.replaced.take() else { return };
        let Replaced { lesson, course, offers, ideas, planned, language, reading, talks, at, .. } = replaced;
        self.language = language.unwrap_or(self.language);
        let whole = course.is_some();
        self.talks.retain(|talk| talk.lines.is_some() || (!whole && talk.id != lesson.id));
        let at = at.min(self.talks.len());
        self.talks.splice(at..at, talks);
        if let Some(course) = course {
            self.course = course;
            (self.offers, self.ideas, self.planned) = (offers, ideas, planned);
            self.reading = reading;
        } else if let Some(planned) = self.course.iter_mut().find(|planned| planned.id == lesson.id) {
            *planned = lesson;
        }
    }
}

impl State {
    /// Puts an empty lesson in place of the old one, or of the whole course, and returns the request for it.
    fn begin_again(&mut self, id: &str, whole: bool) -> Result<String> {
        let at = self.saved.course.iter().position(|lesson| lesson.id == id).ok_or(Error::NoLesson)?;
        let goes = |talk: &Talk| whole || talk.id == id;
        let busy = self.saved.talks.iter().any(|talk| goes(talk) && self.turns.contains_key(&talk.id));
        if busy || self.saved.replaced.is_some() {
            return Err(Error::StillAnswering);
        }
        // A lesson that was written ahead builds on the old one, and nobody has seen it.
        for ahead in self.saved.course.iter_mut().filter(|lesson| !whole && lesson.prepared && lesson.id != id) {
            ahead.prepared = false;
            self.saved.talks.retain(|talk| talk.id != ahead.id);
        }
        let lesson = self.saved.course[at].clone();
        let first = self.saved.talks.iter().position(&goes).unwrap_or_default();
        let talks = self.saved.talks.extract_if(.., |talk| goes(talk)).collect();
        let fresh = || vec![Planned::new(FIRST_LESSON, "")];
        let course = whole.then(|| std::mem::replace(&mut self.saved.course, fresh()));
        // When only one lesson is replaced, the learner may go on choosing others meanwhile.
        let (offers, ideas, planned) = if whole {
            let Saved { offers, ideas, planned, .. } = &mut self.saved;
            // What they took off stays off. It has no conversation any more, so it would be written anew.
            let refused = offers.iter().filter(|offer| offer.refused.is_some()).cloned().collect();
            (std::mem::replace(offers, refused), std::mem::take(ideas), planned.replace(false))
        } else {
            Default::default()
        };
        let at = if whole { 0 } else { at };
        let reading = self.saved.reading.take();
        // Everything that the learner has is written again, so it can be in the language that they use now.
        let language = (whole || self.one_lesson).then(|| std::mem::replace(&mut self.saved.language, self.language));
        self.saved.replaced = Some(Replaced {
            lesson,
            course,
            offers,
            left_out: Vec::new(),
            ideas,
            planned,
            language,
            reading,
            talks,
            at: first,
        });
        let lesson = &mut self.saved.course[at];
        (lesson.done, lesson.prepared) = (false, false);
        self.saved.reading = Some(id.to_owned());
        if self.one_lesson || lesson.title.is_empty() {
            let request = if self.one_lesson { FIRST_CHANGE_MESSAGE } else { FIRST_MESSAGE }.to_owned();
            self.saved.talks.push(Talk { id: id.to_owned(), ..Talk::default() });
            self.begin(id, Message::new(Speaker::You, &request))?;
            return Ok(request);
        }
        Ok(prompt::again(&self.begin_lesson(at)))
    }

    /// The new lesson is complete, so the old one can go.
    pub(super) fn keep_rebuilt(&mut self, id: &str) {
        self.saved.replaced = None;
        // The sessions of its questions know the old lesson. A follow-up starts a new one, with the new lesson.
        let of_lesson = |talk: &Talk| talk.lines.is_some() && self.lesson_of(talk).is_some_and(|it| it.id == id);
        let old: Vec<bool> = self.saved.talks.iter().map(of_lesson).collect();
        for (talk, _) in self.saved.talks.iter_mut().zip(old).filter(|(_, old)| *old) {
            talk.session = None;
        }
    }
}

impl Tutor {
    /// Writes a lesson again from the code as it is now, without its conversation. The questions about its code
    /// stay.
    pub async fn rebuild_lesson(&self, id: &str) -> Result<()> {
        self.rebuild(id, false).await
    }

    /// Starts the course again from the first lesson. The learner's background stays.
    pub async fn rebuild_course(&self) -> Result<()> {
        self.rebuild(FIRST_LESSON, true).await
    }

    async fn rebuild(&self, id: &str, whole: bool) -> Result<()> {
        let begun = self.begin_rebuild(id, whole).await;
        let begun = match begun {
            Ok(request) => {
                let begun = self.answer(id, request).await;
                if begun.is_err() {
                    self.shared.state().saved.restore();
                }
                begun
            }
            Err(error) => Err(error),
        };
        if begun.is_err() {
            self.shared.work_ahead();
        }
        begun
    }

    async fn begin_rebuild(&self, id: &str, whole: bool) -> Result<String> {
        let idle = |state: &State| {
            if whole && state.is_answering_learner() { Err(Error::StillAnswering) } else { Ok(()) }
        };
        let _pause = self.shared.pause(idle).await?;
        let mut state = self.shared.state();
        let request = state.begin_again(id, whole)?;
        for (agent, session) in state.drop_checks(id) {
            agent.cancel(&session).ok(); // Fails only when the agent has gone, and the check with it.
        }
        Ok(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_from_an_older_file_comes_back_as_planned() {
        let old = serde_json::json!({
            "lesson": Planned::new("a", "One"),
            "course": [Planned::new("a", "One"), Planned::new("b", "Two")],
            "left_out": ["The README. It is short."],
            "talks": [],
            "at": 0,
        });
        let mut replaced: Replaced = serde_json::from_value(old).unwrap();
        replaced.upgrade();
        assert_eq!((replaced.planned, replaced.offers.len()), (Some(true), 1));
    }
}

//! How the learner changes the course: they add, skip and move lessons, and ask for more to choose from. Nothing here
//! starts to write a lesson, because they may change several things. [`Tutor::work_ahead`] does, when they are done.

use serde::Serialize;
use ts_rs::TS;

use super::ahead::{Begun, SEARCH};
use super::{State, Tutor};
use crate::course::{Offer, Planned, Refusal};
use crate::store::Talk;
use crate::{Error, Result, prompt};

/// Whether the agent is looking for more lessons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Search {
    Idle,
    Running,
    /// The last one ended without any lesson.
    Failed,
}

impl State {
    pub(super) fn search(&self) -> Search {
        match (self.turns.contains_key(SEARCH), self.found_nothing) {
            (true, _) => Search::Running,
            (false, true) => Search::Failed,
            (false, false) => Search::Idle,
        }
    }

    /// Where a lesson is that the learner hasn't opened. The others are part of what they were taught.
    fn unopened(&self, id: &str) -> Result<usize> {
        let at = self.saved.course.iter().position(|lesson| lesson.id == id).ok_or(Error::NoLesson)?;
        let lesson = &self.saved.course[at];
        let opened = lesson.done || (!lesson.prepared && self.talk(id).is_some());
        if opened { Err(Error::LessonOpened) } else { Ok(at) }
    }

    /// Moves a lesson from the course to the offers. One that is already written stays saved.
    fn refuse(&mut self, id: &str, refusal: Refusal) -> Result<()> {
        let at = self.unopened(id)?;
        let Planned { id, title, why, angle, builds_on, .. } = self.saved.course.remove(at);
        self.saved.offers.insert(0, Offer { id, title, angle, why, builds_on, refused: Some(refusal) });
        Ok(())
    }

    /// Puts an offer at the end of the course.
    fn add(&mut self, id: &str) -> Result<()> {
        let at = self.saved.offers.iter().position(|offer| offer.id == id).ok_or(Error::NoLesson)?;
        let Offer { id, title, angle, why, builds_on, .. } = self.saved.offers.remove(at);
        let prepared = self.talk(&id).is_some();
        self.saved.course.push(Planned { angle, why, builds_on, prepared, ..Planned::new(id, title) });
        Ok(())
    }

    /// Changes places with the lesson before or after it, unless the learner has opened that one.
    fn move_by_one(&mut self, id: &str, up: bool) -> Result<()> {
        let at = self.unopened(id)?;
        let other = if up { at.checked_sub(1) } else { Some(at + 1) };
        let Some(other) = other.filter(|other| *other < self.saved.course.len()) else { return Ok(()) };
        self.unopened(&self.saved.course[other].id)?;
        self.saved.course.swap(at, other);
        Ok(())
    }

    fn begin_search(&mut self, wish: &str) -> Result<Begun> {
        self.check_not_paused()?;
        if self.saved.course.is_empty() || self.one_lesson {
            return Err(Error::NoLesson);
        }
        if self.turns.contains_key(SEARCH) {
            return Err(Error::StillAnswering);
        }
        self.saved.talks.push(Talk { id: SEARCH.to_owned(), ..Talk::default() });
        self.begin(SEARCH, String::new())?;
        self.found_nothing = true; // Until it finds something.
        Ok(Begun { id: SEARCH.to_owned(), prompt: prompt::search(&self.saved.course, &self.saved.offers, wish) })
    }
}

impl Tutor {
    /// Adds a lesson that was offered, or brings back one that they took off.
    pub async fn add_lesson(&self, id: &str) -> Result<()> {
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            state.add(id)?;
        }
        self.shared.save().await
    }

    /// Takes a lesson that the learner hasn't opened off the course.
    pub async fn refuse_lesson(&self, id: &str, refusal: Refusal) -> Result<()> {
        let being_written = {
            let state = self.shared.state();
            state.check_not_paused()?;
            state.unopened(id)?;
            state.turns.contains_key(id)
        };
        // Half a lesson is of no use.
        let pause =
            if being_written { Some(self.shared.pause(|state| state.unopened(id).map(|_| ())).await?) } else { None };
        self.shared.state().refuse(id, refusal)?;
        drop(pause);
        self.shared.save().await
    }

    pub async fn move_lesson(&self, id: &str, up: bool) -> Result<()> {
        {
            let mut state = self.shared.state();
            state.check_not_paused()?;
            state.move_by_one(id, up)?;
        }
        self.shared.save().await
    }

    /// Asks for lessons about what the learner wants to understand, or for more of any kind when `wish` is empty.
    pub fn find_lessons(&self, wish: &str) -> Result<()> {
        let begun = self.shared.state().begin_search(wish.trim())?;
        self.shared.launch_ahead(Some(begun));
        Ok(())
    }

    /// Writes the next lesson, if that isn't done or under way.
    pub fn work_ahead(&self) {
        self.shared.work_ahead();
    }
}

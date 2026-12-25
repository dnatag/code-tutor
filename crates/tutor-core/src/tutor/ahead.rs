//! What the agent does while the learner reads: it plans the course after the first lesson, and
//! then keeps one lesson written ahead. All of it can fail quietly, because it can be done again.

use std::sync::Arc;

use super::{Shared, State};
use crate::course::{Planned, Progress};
use crate::store::{Saved, Talk};
use crate::{Error, Event, Message, Result, Speaker, prompt};

/// The id of the conversation that plans the course. The learner never sees it.
pub(super) const PLAN: &str = "plan";
/// The same for one that looks for more lessons.
pub(super) const SEARCH: &str = "search";

/// Whether the learner never sees this conversation.
pub(super) fn is_hidden(id: &str) -> bool {
    id == PLAN || id == SEARCH
}

/// A turn that has begun and must be launched.
pub(super) struct Begun {
    pub id: String,
    pub prompt: String,
}

/// Removes what was being written when the app stopped.
pub(super) fn forget_unfinished(saved: &mut Saved) {
    let Saved { course, talks, .. } = saved;
    talks.retain(|talk| {
        let is_opened = course.iter().any(|lesson| lesson.id == talk.id && !lesson.prepared);
        !is_hidden(&talk.id) && (is_opened || talk.lines.is_some() || talk.messages.len() >= 2)
    });
    for lesson in course {
        lesson.prepared &= talks.iter().any(|talk| talk.id == lesson.id);
    }
}

impl State {
    /// Whether a conversation is one the learner hasn't opened.
    pub fn is_ahead(&self, id: &str) -> bool {
        is_hidden(id) || self.is_dropped(id) || self.planned(id).is_some_and(|lesson| lesson.prepared)
    }

    /// Whether this is a lesson that the learner took off the course. While it is being written, it may already be back
    /// under another id.
    pub fn is_dropped(&self, id: &str) -> bool {
        !is_hidden(id) && self.planned(id).is_none() && self.talk(id).is_some_and(|talk| talk.lines.is_none())
    }

    /// Whether a lesson can be added to the course. It may have been written before the learner took it off.
    pub fn is_offered(&self, id: &str) -> bool {
        self.saved.offers.iter().any(|offer| offer.id == id)
    }

    pub fn is_planning(&self) -> bool {
        self.turns.contains_key(PLAN)
    }

    pub fn is_answering_learner(&self) -> bool {
        self.turns.keys().any(|id| !self.is_ahead(id))
    }

    pub fn check_not_paused(&self) -> Result<()> {
        if self.paused { Err(Error::Paused) } else { Ok(()) }
    }

    fn is_working_ahead(&self) -> bool {
        self.turns.keys().any(|id| self.is_ahead(id))
    }

    pub fn progress(&self, id: &str) -> Progress {
        let Some(lesson) = self.planned(id) else { return Progress::New };
        match self.talk(id) {
            _ if lesson.done => Progress::Done,
            None => Progress::New,
            Some(_) if !lesson.prepared => Progress::Started,
            Some(_) if self.turns.contains_key(id) => Progress::Writing,
            Some(_) => Progress::Ready,
        }
    }

    /// Begins to plan the lessons after the first one, unless that is done or under way.
    pub fn begin_plan(&mut self) -> Option<Begun> {
        let held_back = self.closing || self.paused;
        if held_back
            || self.one_lesson
            || self.saved.course.is_empty()
            || self.saved.planned == Some(true)
            || self.is_working_ahead()
        {
            return None;
        }
        self.saved.talks.push(Talk { id: PLAN.to_owned(), ..Talk::default() });
        self.begin(PLAN, Message::new(Speaker::You, "")).expect("the plan has a conversation and isn't being answered");
        Some(Begun { id: PLAN.to_owned(), prompt: prompt::plan(&self.saved.course, &self.saved.offers) })
    }

    /// The lesson that the learner opened last.
    pub fn reading(&self) -> Option<&Planned> {
        let opened = |lesson: &&Planned| !lesson.prepared && self.talk(&lesson.id).is_some();
        let last = self.saved.reading.as_deref().and_then(|id| self.planned(id)).filter(opened);
        last.or_else(|| self.saved.course.iter().rfind(opened))
    }

    /// Begins what the learner needs next: the plan, or the lesson after the one they opened last. Everything that
    /// may leave that missing calls this, and it does nothing when it is there or under way.
    pub fn begin_ahead(&mut self) -> Option<Begun> {
        let reading = self.reading()?;
        // The next lesson can't build on one that is still being written, and that one's end calls this again.
        if self.closing
            || self.paused
            || self.one_lesson
            || self.is_working_ahead()
            || self.turns.contains_key(&reading.id)
            || reading.title.is_empty()
        {
            return None;
        }
        if self.saved.planned != Some(true) {
            return self.begin_plan();
        }
        // They may still move or skip the next one. `Tutor::choose_lessons` calls this when they are done.
        if self.choosing {
            return None;
        }
        // The next lesson builds on this one, so mistakes must be out of it first.
        if self.is_checking(&reading.id) {
            return None;
        }
        let next = self.saved.course.iter().position(|lesson| lesson.id == reading.id)? + 1;
        let id = self.saved.course.get(next)?.id.clone();
        if self.talk(&id).is_some() {
            return None;
        }
        self.saved.course[next].prepared = true;
        let request = self.begin_lesson(next);
        Some(Begun { id, prompt: prompt::ahead(&request) })
    }
}

/// Holds back everything new while lessons are replaced or who answers is changed. That takes several steps, and what
/// began in between would have the old state. Call [`Shared::work_ahead`] after it.
pub(super) struct Pause<'a>(&'a Shared);

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        self.0.state().paused = false;
    }
}

impl Shared {
    /// Stops work ahead, unless `check` finds a reason not to.
    pub(super) async fn pause(&self, check: impl FnOnce(&State) -> Result<()>) -> Result<Pause<'_>> {
        {
            let mut state = self.state();
            state.check_not_paused()?;
            check(&state)?;
            state.paused = true;
        }
        let pause = Pause(self);
        self.stop_ahead().await?;
        Ok(pause)
    }

    pub(super) fn launch_ahead(self: &Arc<Self>, begun: Option<Begun>) {
        if let Some(Begun { id, prompt }) = begun {
            self.launch(&id, prompt);
            (self.on_event)(Event::Course);
        }
    }

    /// Stops what is being written ahead. [`Self::work_ahead`] starts it again.
    async fn stop_ahead(&self) -> Result<()> {
        let turns: Vec<String> = {
            let state = self.state();
            state.turns.keys().filter(|id| state.is_ahead(id)).cloned().collect()
        };
        for id in &turns {
            self.cancel(id)?;
        }
        if !self.until(|state| !state.is_working_ahead()).await {
            return Err(Error::AgentBusy);
        }
        Ok(())
    }

    pub(super) fn work_ahead(self: &Arc<Self>) {
        let begun = self.state().begin_ahead();
        self.launch_ahead(begun);
    }
}

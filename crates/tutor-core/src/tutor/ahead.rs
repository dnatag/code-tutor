//! What the agent does while the learner reads: it plans the course after the first lesson, and
//! then keeps one lesson written ahead. All of it can fail quietly, because it can be done again.

use std::sync::Arc;

use super::{Shared, State};
use crate::course::Progress;
use crate::store::{Saved, Talk};
use crate::{Error, Event, Result, prompt};

/// The id of the conversation that plans the course. The learner never sees it.
pub(super) const PLAN: &str = "plan";

/// A turn that has begun and must be launched.
pub(super) struct Begun {
    pub id: String,
    pub prompt: String,
}

/// Removes what was being written when the app stopped.
pub(super) fn forget_unfinished(saved: &mut Saved) {
    let Saved { course, talks, .. } = saved;
    talks.retain(|talk| {
        let prepared = course.iter().any(|lesson| lesson.id == talk.id && lesson.prepared);
        talk.id != PLAN && !(prepared && talk.messages.len() < 2)
    });
    for lesson in course {
        lesson.prepared &= talks.iter().any(|talk| talk.id == lesson.id);
    }
}

impl State {
    /// Whether a conversation is one the learner hasn't opened.
    pub fn is_ahead(&self, id: &str) -> bool {
        id == PLAN || self.planned(id).is_some_and(|lesson| lesson.prepared)
    }

    pub fn is_planning(&self) -> bool {
        self.turns.contains_key(PLAN)
    }

    pub fn is_answering_learner(&self) -> bool {
        self.turns.keys().any(|id| !self.is_ahead(id))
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
        if self.saved.course.len() != 1 || self.is_working_ahead() {
            return None;
        }
        self.saved.talks.push(Talk { id: PLAN.to_owned(), ..Talk::default() });
        self.begin(PLAN, String::new()).expect("the plan has a conversation and isn't being answered");
        Some(Begun { id: PLAN.to_owned(), prompt: prompt::plan(&self.saved.course) })
    }

    /// Begins to write the lesson after the one the learner is at, unless it exists.
    pub fn begin_next_lesson(&mut self) -> Option<Begun> {
        if self.is_working_ahead() {
            return None;
        }
        let at = self.saved.course.iter().rposition(|lesson| self.progress(&lesson.id) == Progress::Started)?;
        let id = self.saved.course.get(at + 1)?.id.clone();
        // While the learner's own lesson is being written, the next one couldn't build on it.
        if self.talk(&id).is_some() || self.turns.contains_key(&self.saved.course[at].id) {
            return None;
        }
        self.saved.course[at + 1].prepared = true;
        let request = self.begin_lesson(at + 1);
        Some(Begun { id, prompt: prompt::ahead(&request) })
    }
}

impl Shared {
    pub(super) fn launch_ahead(self: &Arc<Self>, begun: Option<Begun>) {
        if let Some(Begun { id, prompt }) = begun {
            self.launch(&id, prompt);
            (self.on_event)(Event::Course);
        }
    }

    /// Stops what is being written ahead, and says whether that was the plan.
    pub(super) async fn stop_ahead(&self) -> Result<bool> {
        let (planning, turns) = {
            let state = self.state();
            let turns: Vec<String> = state.turns.keys().filter(|id| state.is_ahead(id)).cloned().collect();
            (state.is_planning(), turns)
        };
        for id in &turns {
            self.cancel(id)?;
        }
        if !self.until(|state| !state.is_working_ahead()).await {
            return Err(Error::AgentBusy);
        }
        Ok(planning)
    }

    /// Continues what [`Self::stop_ahead`] stopped, or looks for something to write.
    pub(super) fn resume_ahead(self: &Arc<Self>, planning: bool) {
        let begun = {
            let mut state = self.state();
            if planning { state.begin_plan() } else { state.begin_next_lesson() }
        };
        self.launch_ahead(begun);
    }
}

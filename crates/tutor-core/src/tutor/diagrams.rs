//! Checking the diagrams in a finished answer, and asking the agent once for better ones.

use std::sync::Arc;

use super::{Doing, Shared};
use crate::answer::Answer;
use crate::{Event, diagram, prompt};

impl Shared {
    /// Makes sure that every diagram in the answer can be drawn. Whatever goes wrong here, the answer stays: a diagram
    /// that can't be drawn is left out, and the text around it has to do.
    pub(super) async fn check_diagrams(&self, id: &str) {
        let has_code = |link: &str| self.project.has_code(link);
        let (said, agent, session) = {
            let state = self.state();
            let Some(turn) = state.turns.get(id).filter(|turn| !turn.cancelled) else { return };
            let Some(session) = turn.session.clone() else { return };
            let Some(agent) = state.open.get(&session) else { return };
            (turn.answer.text(), Arc::clone(agent), session)
        };
        let checked = diagram::check(&said, has_code);
        {
            let mut state = self.state();
            let Some(turn) = state.turns.get_mut(id) else { return };
            turn.checked = Some(checked.text);
            if checked.problems.is_empty() {
                return;
            }
            turn.redrawn = Some(Answer::default());
            turn.now_does(Doing::Redrawing, None);
        }
        (self.on_event)(Event::Changed { talk: id.to_owned() });
        if agent.prompt(&session, prompt::redraw(&checked.problems)).await.is_err() {
            return; // The agent starts again with the next message.
        }
        let mut state = self.state();
        let Some(turn) = state.turns.get_mut(id).filter(|turn| !turn.cancelled) else { return };
        if let Some(redrawn) = &turn.redrawn {
            turn.checked = Some(diagram::correct(&said, &redrawn.text(), has_code));
        }
    }
}

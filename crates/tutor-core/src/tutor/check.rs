//! Checking the facts in a finished lesson. The learner can't tell when a lesson is wrong, and the agent that wrote it
//! believes itself, so a new session reads the code again and proposes corrections. Another new session has to agree
//! with each of them before it goes into the lesson.

use std::sync::Arc;

use agent_client_protocol::v1::schema::StopReason;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{FAILED, STOPPED, Shared, State, Tutor};
use crate::answer::Answer;
use crate::change::links_of;
use crate::store::Speaker;
use crate::{Error, Event, Result, diagram, prompt};

/// Something that a lesson said and that isn't so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Correction {
    /// The words of the lesson.
    pub says: String,
    pub because: String,
    pub instead: String,
    /// Whether the lesson has the new words now. False when the old ones weren't found in it exactly.
    pub applied: bool,
}

/// How far the check of a lesson is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export)]
pub enum FactCheck {
    /// Not checked, and why if that failed.
    Missing {
        problem: Option<String>,
    },
    Running,
    Done {
        corrections: Vec<Correction>,
    },
}

/// A check that isn't complete, by the id of its lesson.
pub(super) enum Checking {
    Running {
        /// Known once the agent is ready.
        session: Option<String>,
        answer: Answer,
    },
    Failed(String),
}

impl State {
    /// The text of a lesson, if it was written to the end.
    fn lesson_text(&self, id: &str) -> Option<&str> {
        self.planned(id)?;
        let lesson = self.talk(id)?.messages.get(1).filter(|message| message.from == Speaker::Tutor)?;
        let complete = !lesson.text.contains(FAILED) && !lesson.text.ends_with(STOPPED);
        complete.then_some(lesson.text.as_str())
    }

    pub fn is_checking(&self, id: &str) -> bool {
        matches!(self.checks.get(id), Some(Checking::Running { .. }))
    }

    /// None for anything but a written lesson.
    pub fn fact_check(&self, id: &str) -> Option<FactCheck> {
        self.lesson_text(id)?;
        Some(match (self.checks.get(id), &self.talk(id)?.corrections) {
            (Some(Checking::Running { .. }), _) => FactCheck::Running,
            (_, Some(corrections)) => FactCheck::Done { corrections: corrections.clone() },
            (Some(Checking::Failed(problem)), None) => FactCheck::Missing { problem: Some(problem.clone()) },
            (None, None) => FactCheck::Missing { problem: None },
        })
    }

    /// Returns the lesson to check, unless that is done or under way.
    pub fn begin_check(&mut self, id: &str) -> Option<String> {
        if self.closing || self.is_checking(id) || self.talk(id)?.corrections.is_some() {
            return None;
        }
        let lesson = self.lesson_text(id)?.to_owned();
        self.checks.insert(id.to_owned(), Checking::Running { session: None, answer: Answer::default() });
        Some(lesson)
    }

    /// The answer of the check that has this session.
    pub fn check_in(&mut self, session: &str) -> Option<&mut Answer> {
        self.checks.values_mut().find_map(|check| match check {
            Checking::Running { session: Some(own), answer } if own == session => Some(answer),
            _ => None,
        })
    }

    fn end_check(
        &mut self,
        id: &str,
        lesson: &str,
        checked: std::result::Result<Vec<Correction>, String>,
        has_code: impl Fn(&str) -> bool,
    ) {
        self.checks.remove(id);
        if self.lesson_text(id) != Some(lesson) {
            return; // It was written again meanwhile.
        }
        let mut corrections = match checked {
            Ok(corrections) => corrections,
            Err(problem) => {
                self.checks.insert(id.to_owned(), Checking::Failed(problem));
                return;
            }
        };
        let text = apply(lesson, &mut corrections, has_code);
        if let Some(planned) = self.saved.course.iter_mut().find(|planned| planned.id == id) {
            for correction in corrections.iter().filter(|correction| correction.applied) {
                planned.title = planned.title.replace(&correction.says, &correction.instead);
            }
        }
        if let Some(talk) = self.talk_mut(id) {
            talk.messages[1].text = text;
            talk.untold = !corrections.is_empty();
            talk.corrections = Some(corrections);
        }
    }
}

impl Tutor {
    /// Checks a lesson that wasn't checked yet, or whose check failed.
    pub fn check_lesson(&self, id: &str) -> Result<()> {
        if self.shared.state().planned(id).is_none() {
            return Err(Error::NoLesson);
        }
        let lesson = self.shared.state().begin_check(id);
        self.shared.launch_check(id, lesson);
        Ok(())
    }
}

impl Shared {
    pub(super) fn launch_check(self: &Arc<Self>, id: &str, lesson: Option<String>) {
        let Some(lesson) = lesson else { return };
        let (shared, id) = (Arc::clone(self), id.to_owned());
        tokio::spawn(async move {
            (shared.on_event)(Event::Changed { talk: id.clone() });
            let checked = shared.check(&id, &lesson).await;
            // The next lesson builds on this one, so it waited. Under the same lock, as at the end of a turn.
            let next = {
                let mut state = shared.state();
                state.end_check(&id, &lesson, checked, |link| shared.project.has_code(link));
                state.begin_ahead()
            };
            shared.launch_ahead(next);
            if let Err(error) = shared.save().await {
                shared.state().checks.insert(id.clone(), Checking::Failed(error.to_string()));
            }
            (shared.on_event)(Event::Changed { talk: id });
            (shared.on_event)(Event::Course);
        });
    }

    /// The error is for the learner.
    async fn check(self: &Arc<Self>, id: &str, lesson: &str) -> std::result::Result<Vec<Correction>, String> {
        let change = self.project.change().is_some();
        let request = prompt::check(self.project.root(), change, &self.state().background, lesson);
        let mut found = self.ask_reviewer(id, request, read).await?;
        if !found.is_empty() {
            // Reviewers misread code too, and a false correction is worse than none. So another one, who
            // hasn't made up its mind, has to agree.
            let request = prompt::judge(self.project.root(), change, lesson, &found);
            let accepted = self.ask_reviewer(id, request, accepted).await?;
            let mut number = 0;
            found.retain(|_| {
                number += 1;
                accepted.contains(&number)
            });
        }
        Ok(found)
    }

    /// Asks in a session of its own. `read` gives None for an answer that isn't one.
    async fn ask_reviewer<T>(
        self: &Arc<Self>,
        id: &str,
        request: String,
        read: impl Fn(&str) -> Option<T>,
    ) -> std::result::Result<T, String> {
        let said = async {
            let agent = self.current_agent().await?;
            let made = agent.create().await?;
            let session = made.id.clone();
            self.prepare(&agent, made).await?;
            let running = Checking::Running { session: Some(session.clone()), answer: Answer::default() };
            self.state().checks.insert(id.to_owned(), running);
            let ended = agent.prompt(&session, request).await;
            let mut state = self.state();
            state.open.remove(&session);
            Ok::<_, Error>(match (ended?, state.checks.get(id)) {
                (StopReason::EndTurn, Some(Checking::Running { answer, .. })) => Some(answer.text()),
                _ => None,
            })
        };
        let said = said.await.map_err(|error| error.to_string())?;
        said.as_deref().and_then(read).ok_or_else(|| "The agent didn't finish the check".to_owned())
    }
}

const SAYS: &str = "SAYS:";
const BECAUSE: &str = "WRONG BECAUSE:";
const INSTEAD: &str = "INSTEAD:";

/// Reads what the checker found. None when it says neither that something is wrong nor that all is right.
fn read(answer: &str) -> Option<Vec<Correction>> {
    let mut found: Vec<[String; 3]> = Vec::new();
    let mut part = None;
    for line in answer.lines() {
        // Agents like to make such words bold.
        let plain = line.trim_start_matches(['*', '-', ' ']);
        let marker = [SAYS, BECAUSE, INSTEAD]
            .iter()
            .enumerate()
            .find_map(|(index, marker)| Some((index, plain.strip_prefix(marker)?.trim_start_matches("**"))));
        let line = match marker {
            Some((index, rest)) => {
                if index == 0 {
                    found.push(Default::default());
                }
                part = Some(index);
                rest
            }
            None => line,
        };
        if let (Some(part), Some(last)) = (part, found.last_mut()) {
            last[part].push_str(line);
            last[part].push('\n');
        }
    }
    if found.is_empty() && !answer.contains("ALL RIGHT") {
        return None;
    }
    let corrections = found.into_iter().map(|parts| {
        let [says, because, instead] = parts.map(|part| part.trim().to_owned());
        let (says, instead) = match (unquoted(&says), unquoted(&instead)) {
            (Some(says), Some(instead)) => (says.to_owned(), instead.to_owned()),
            _ => (says, instead),
        };
        Correction { says, because, instead, applied: false }
    });
    Some(corrections.filter(|found| !found.says.is_empty() && found.says != found.instead).collect())
}

/// The numbers of the corrections that the second reviewer agrees with. None when it judged nothing.
fn accepted(answer: &str) -> Option<Vec<usize>> {
    let verdicts: Vec<(usize, bool)> = answer
        .lines()
        .filter_map(|line| {
            let line = line.trim_start_matches(|character: char| !character.is_ascii_digit());
            let end = line.find(|character: char| !character.is_ascii_digit())?;
            let verdict = line[end..].trim_start_matches(|character: char| !character.is_alphabetic());
            let accepts = verdict.starts_with("ACCEPT");
            (accepts || verdict.starts_with("REJECT")).then_some((line[..end].parse().ok()?, accepts))
        })
        .collect();
    let accepted = verdicts.iter().filter(|(_, accepts)| *accepts).map(|(number, _)| *number).collect();
    (!verdicts.is_empty()).then_some(accepted)
}

fn unquoted(text: &str) -> Option<&str> {
    [('"', '"'), ('“', '”')].iter().find_map(|(open, close)| text.strip_prefix(*open)?.strip_suffix(*close))
}

/// Puts the corrections into the lesson, except those that would break a diagram or link to nothing.
fn apply(lesson: &str, corrections: &mut [Correction], has_code: impl Fn(&str) -> bool) -> String {
    let mut text = lesson.to_owned();
    for correction in corrections {
        let Correction { says, instead, applied, .. } = correction;
        let better = text.replace(says.as_str(), instead);
        let links_work = links_of(instead).all(|link| says.contains(link) || has_code(link));
        let problems = |text: &str| diagram::check(text, &has_code).problems.len();
        *applied = better != text && links_work && problems(&better) <= problems(&text);
        if *applied {
            text = better;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUND: &str = "I found two.\n\nSAYS: \"Click **Go**.\"\nWRONG BECAUSE: it says Start (index.html:3).\n\
                         INSTEAD: \"Click **Start**.\"\n\n**SAYS:** [a.rs:1](a.rs:1)\n**WRONG BECAUSE:** it is\nlower.\n\
                         **INSTEAD:** [a.rs:9](a.rs:9)";

    #[test]
    fn reads_corrections() {
        let found = read(FOUND).unwrap();
        assert_eq!((found[0].says.as_str(), found[0].instead.as_str()), ("Click **Go**.", "Click **Start**."));
        assert_eq!((found[1].says.as_str(), found[1].because.as_str()), ("[a.rs:1](a.rs:1)", "it is\nlower."));
        assert_eq!(read("Fine. ALL RIGHT").unwrap(), []);
        assert_eq!(read("I had no time."), None);
    }

    #[test]
    fn reads_what_was_accepted() {
        let answer = "Here:\n1. REJECT: no (a.rs:3)\n**2.** ACCEPT it is\n3 — ACCEPT — yes\n4. perhaps";
        assert_eq!(accepted(answer), Some(vec![2, 3]));
        assert_eq!(accepted("1. REJECT x"), Some(vec![]));
        assert_eq!(accepted("I agree with 2 of them"), None);
    }

    #[test]
    fn corrects_the_lesson() {
        let mut found = read(FOUND).unwrap();
        let lesson = "Click **Go**. See [a.rs:1](a.rs:1).";
        assert_eq!(apply(lesson, &mut found, |_| true), "Click **Start**. See [a.rs:9](a.rs:9).");
        assert_eq!(apply(lesson, &mut found, |_| false), "Click **Start**. See [a.rs:1](a.rs:1).");
        assert_eq!((found[0].applied, found[1].applied), (true, false));
    }

    #[test]
    fn a_correction_never_breaks_a_diagram() {
        let lesson = "```mermaid\nflowchart TD\n  A[\"Ask\"]\n  click A \"a.rs:1\"\n```";
        let mut found = read("SAYS: A[\"Ask\"]\nWRONG BECAUSE: x\nINSTEAD: A[ask(b)]").unwrap();
        assert_eq!(apply(lesson, &mut found, |_| true), lesson);
        assert!(!found[0].applied);
    }
}

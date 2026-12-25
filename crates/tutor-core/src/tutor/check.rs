//! Checking the facts in a finished lesson. The learner can't tell when a lesson is wrong, and the agent that wrote it
//! believes itself, so a new session reads the code again and proposes corrections. Another new session has to agree
//! with each of them before it goes into the lesson.
//!
//! The code goes on changing, so the learner can have a lesson checked again.

use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::v1::schema::StopReason;
use serde::{Deserialize, Serialize};
use tokio::time::timeout;
use ts_rs::TS;
use uuid::Uuid;

use super::{Shared, State, Tutor};
use crate::acp::Agent;
use crate::answer::Answer;
use crate::change::links_of;
use crate::seen::{Files, Seen, Since};
use crate::store::{Saved, Speaker, Talk};
use crate::{Error, Event, Project, Result, diagram, prompt};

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
        problem: Option<Error>,
    },
    Running,
    Done {
        corrections: Vec<Correction>,
        /// Why a later check failed, or why this one isn't saved.
        problem: Option<Error>,
    },
}

/// A check that isn't complete, by the id of its lesson.
pub(super) enum Checking {
    Running {
        /// Tells it from an earlier check of the same lesson, which may still be ending.
        check: Uuid,
        /// Known once the agent is ready.
        session: Option<String>,
        answer: Answer,
    },
    Failed(Error),
}

/// A check that has begun, and what it is about.
pub(super) struct BegunCheck {
    check: Uuid,
    id: String,
    lesson: String,
    /// Whether the lesson was written just now, so that it is about the code as it is.
    is_new: bool,
    /// The code behind the lesson when it was written or last checked.
    seen: Option<Seen>,
}

/// A lesson as the reviewers get it.
struct Current {
    /// With links that lead to where the code is now.
    text: String,
    /// None when nobody knows.
    since: Option<Since>,
    /// The code that the reviewers get to see.
    files: Files,
}

/// A lesson after its check.
struct Checked {
    text: String,
    corrections: Vec<Correction>,
    /// None for a lesson about a change, whose code never changes.
    seen: Option<Seen>,
}

impl BegunCheck {
    fn look(&self, project: &Project) -> Current {
        let mut files = Files::new(project);
        let (text, since) = match &self.seen {
            Some(seen) => {
                let (text, since) = seen.compare(&mut files, &self.lesson);
                (text, Some(since))
            }
            None => {
                // Only to read the files now, because the reviewers may take minutes, and agents go on meanwhile.
                Seen::now(&mut files, &self.lesson, None);
                (self.lesson.clone(), (self.is_new || project.change().is_some()).then(Since::default))
            }
        };
        Current { text, since, files }
    }

    /// What to remember about the code that a text links to.
    fn see(&self, project: &Project, files: &mut Files, text: &str) -> Option<Seen> {
        project.change().is_none().then(|| Seen::now(files, text, self.seen.as_ref()))
    }

    /// Puts what the reviewers found into the lesson. A correction can lead to code that no link led to before.
    fn finish(&self, project: &Project, mut current: Current, mut corrections: Vec<Correction>) -> Checked {
        let text = apply(&current.text, &mut corrections, |link| project.has_code(link));
        let seen = self.see(project, &mut current.files, &text);
        Checked { text, corrections, seen }
    }
}

/// How a message ended when its answer wasn't complete, before [`crate::store::Note`].
const STOPPED: &str = "*Stopped.*";
const FAILED: &str = "**That didn't work.**";

/// How long a reviewer may take. The next lesson waits for it.
const LIMIT: Duration = Duration::from_secs(10 * 60);

impl State {
    /// The text of a lesson, if it was written to the end.
    pub(super) fn lesson_text(&self, id: &str) -> Option<&str> {
        if self.planned(id).is_none() && !self.is_offered(id) {
            return None;
        }
        let lesson = self.talk(id)?.messages.get(1).filter(|message| message.from == Speaker::Tutor)?;
        // Older versions wrote it into the text.
        let complete = lesson.note.is_none() && !lesson.text.contains(FAILED) && !lesson.text.ends_with(STOPPED);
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
            (check, corrections) => {
                let problem = match check {
                    Some(Checking::Failed(problem)) => Some(problem.clone()),
                    _ => None,
                };
                match corrections {
                    Some(corrections) => FactCheck::Done { corrections: corrections.clone(), problem },
                    None => FactCheck::Missing { problem },
                }
            }
        })
    }

    /// Begins to check a lesson, unless that is done or under way.
    pub fn begin_check(&mut self, id: &str) -> Option<BegunCheck> {
        let talk = self.talk(id)?;
        if talk.corrections.is_some() {
            return None;
        }
        let is_new = talk.messages.len() == 2; // Otherwise this is after a reply, perhaps in an old lesson.
        Some(BegunCheck { is_new, ..self.begin_check_again(id)? })
    }

    /// The same, also for a lesson that was checked before. Only the learner asks for that, because it costs money.
    fn begin_check_again(&mut self, id: &str) -> Option<BegunCheck> {
        if self.closing || self.is_checking(id) {
            return None;
        }
        let seen = self.talk(id)?.seen.clone();
        let lesson = self.lesson_text(id)?.to_owned();
        let check = Uuid::new_v4();
        self.checks.insert(id.to_owned(), Checking::Running { check, session: None, answer: Answer::default() });
        Some(BegunCheck { check, id: id.to_owned(), lesson, is_new: false, seen })
    }

    /// Whether this check still counts. It doesn't when the lesson is being written again or the project is closed.
    fn is_under_way(&self, begun: &BegunCheck) -> bool {
        let running = self.checks.get(&begun.id);
        !self.closing && matches!(running, Some(Checking::Running { check, .. }) if *check == begun.check)
    }

    pub fn is_check(&self, session: &str) -> bool {
        self.checks
            .values()
            .any(|check| matches!(check, Checking::Running { session: Some(own), .. } if own == session))
    }

    /// The answer of the check that has this session.
    pub fn check_in(&mut self, session: &str) -> Option<&mut Answer> {
        self.checks.values_mut().find_map(|check| match check {
            Checking::Running { session: Some(own), answer, .. } if own == session => Some(answer),
            _ => None,
        })
    }

    /// Begins the checks again that are under way or that failed, for another agent or model: the old one may have no
    /// quota left. A lesson that was checked before keeps that check when a later one fails. Also returns the sessions
    /// to cancel.
    pub fn begin_checks_again(&mut self) -> (Vec<BegunCheck>, Vec<(Arc<Agent>, String)>) {
        let is_open = |(id, check): &(&String, &Checking)| {
            matches!(check, Checking::Running { .. }) || self.talk(id).is_some_and(|talk| talk.corrections.is_none())
        };
        let lessons: Vec<String> = self.checks.iter().filter(is_open).map(|(id, _)| id.clone()).collect();
        let dropped = self.take_checks(|lesson, _| lessons.iter().any(|id| id == lesson));
        (lessons.iter().filter_map(|id| self.begin_check_again(id)).collect(), dropped)
    }

    /// Forgets the check of a lesson that is written again, and of lessons that are gone. Returns their sessions,
    /// which are no longer open, so that nobody waits for them.
    pub fn drop_checks(&mut self, rebuilt: &str) -> Vec<(Arc<Agent>, String)> {
        self.take_checks(|lesson, saved| lesson == rebuilt || !saved.talks.iter().any(|talk| talk.id == lesson))
    }

    fn take_checks(&mut self, goes: impl Fn(&str, &Saved) -> bool) -> Vec<(Arc<Agent>, String)> {
        let Self { checks, open, saved, .. } = self;
        let dropped = checks.extract_if(|lesson, _| goes(lesson, saved));
        dropped
            .filter_map(|(_, check)| {
                let Checking::Running { session: Some(session), .. } = check else { return None };
                Some((open.remove(&session)?, session))
            })
            .collect()
    }

    fn end_check(&mut self, BegunCheck { id, lesson, .. }: &BegunCheck, checked: Result<Checked>) {
        self.checks.remove(id);
        if self.lesson_text(id) != Some(lesson) {
            return; // It was replaced, which should have ended the check.
        }
        let Checked { text, mut corrections, seen } = match checked {
            Ok(checked) => checked,
            Err(problem) => {
                self.checks.insert(id.to_owned(), Checking::Failed(problem));
                return;
            }
        };
        if let Some(planned) = self.saved.course.iter_mut().find(|planned| planned.id == *id) {
            let old = planned.title.clone();
            for correction in corrections.iter().filter(|correction| correction.applied) {
                planned.title = planned.title.replace(&correction.says, &correction.instead);
            }
            let new = planned.title.clone();
            if new != old {
                let Saved { course, offers, .. } = &mut self.saved;
                let others = course.iter_mut().map(|lesson| &mut lesson.builds_on);
                for title in others.chain(offers.iter_mut().map(|offer| &mut offer.builds_on)).flatten() {
                    if *title == old {
                        title.clone_from(&new);
                    }
                }
                for turn in self.turns.values_mut() {
                    for title in turn.titles.iter_mut().filter(|title| **title == old) {
                        title.clone_from(&new);
                    }
                    turn.renamed.push((old.clone(), new.clone()));
                }
            }
        }
        // Also the sessions about some lines, which know the lesson from before.
        let is_about_it = |talk: &Talk| {
            talk.id == *id || talk.lines.is_some() && self.lesson_of(talk).is_some_and(|lesson| lesson.id == *id)
        };
        let earlier_untold = self.saved.talks.iter().any(|talk| talk.untold && is_about_it(talk));
        if corrections.iter().any(|correction| correction.applied) {
            let knows = |talk: &Talk| talk.session.is_some() && is_about_it(talk);
            let told_wrong: Vec<bool> = self.saved.talks.iter().map(knows).collect();
            for (talk, wrong) in self.saved.talks.iter_mut().zip(told_wrong) {
                talk.untold |= wrong;
            }
        }
        if let Some(talk) = self.talk_mut(id) {
            if earlier_untold {
                // One of the sessions hasn't heard about the earlier ones either.
                let earlier = talk.corrections.take().unwrap_or_default();
                corrections.splice(0..0, earlier.into_iter().filter(|correction| correction.applied));
            }
            talk.seen = seen;
            talk.messages[1].text = text;
            talk.corrections = Some(corrections);
        }
    }
}

impl Tutor {
    /// Checks a lesson, also one that was checked before, because the code may have changed since.
    pub fn check_lesson(&self, id: &str) -> Result<()> {
        if self.shared.state().planned(id).is_none() {
            return Err(Error::NoLesson);
        }
        let begun = self.shared.state().begin_check_again(id);
        self.shared.launch_check(begun);
        Ok(())
    }
}

impl Shared {
    /// Lets the agent and model that answer now do the checks that aren't done.
    pub(super) fn check_again(self: &Arc<Self>) {
        let (begun, dropped) = self.state().begin_checks_again();
        for (agent, session) in dropped {
            agent.cancel(&session).ok(); // Then it goes on for nothing, but nobody reads it.
        }
        for check in begun {
            self.launch_check(Some(check));
        }
    }

    pub(super) fn launch_check(self: &Arc<Self>, begun: Option<BegunCheck>) {
        let Some(begun) = begun else { return };
        let shared = Arc::clone(self);
        tokio::spawn(async move {
            (shared.on_event)(Event::Changed { talk: begun.id.clone() });
            let mut current = begun.look(&shared.project);
            if begun.is_new {
                // Before the check, because that takes a while, and it can fail. Not for an old lesson: its code may
                // have changed already, and only a check can tell.
                let seen = begun.see(&shared.project, &mut current.files, &current.text);
                {
                    let mut state = shared.state();
                    if !state.is_under_way(&begun) {
                        return;
                    }
                    if let Some(talk) = state.talk_mut(&begun.id) {
                        talk.seen = seen;
                    }
                }
                shared.save().await.ok(); // The check ends with another one, which says what is wrong.
            }
            let checked = shared.check(&begun, &current).await;
            let checked = checked.map(|corrections| begun.finish(&shared.project, current, corrections));
            // The next lesson builds on this one, so it waited. Under the same lock, as at the end of a turn.
            let (next, lesson) = {
                let mut state = shared.state();
                if !state.is_under_way(&begun) {
                    return;
                }
                state.end_check(&begun, checked);
                (state.begin_ahead(), state.lesson_text(&begun.id).map(str::to_owned))
            };
            shared.launch_ahead(next);
            if let Err(error) = shared.save().await {
                let mut state = shared.state();
                // Unless the lesson is being written or checked again meanwhile.
                if state.lesson_text(&begun.id) == lesson.as_deref() && !state.is_checking(&begun.id) {
                    state.checks.insert(begun.id.clone(), Checking::Failed(error));
                }
            }
            (shared.on_event)(Event::Changed { talk: begun.id });
            (shared.on_event)(Event::Course);
        });
    }

    async fn check(self: &Arc<Self>, begun: &BegunCheck, current: &Current) -> Result<Vec<Correction>> {
        let lesson = &current.text;
        let change = self.project.change().is_some();
        let (learner, language) = {
            let state = self.state();
            (state.learner(), state.saved.language)
        };
        let since = current.since.as_ref();
        let request = prompt::check(self.project.root(), change, &learner, language, lesson, since);
        let mut found = self.ask_reviewer(begun, request, read).await?;
        if !found.is_empty() {
            // Reviewers misread code too, and a false correction is worse than none. So another one, who
            // hasn't made up its mind, has to agree.
            let request = prompt::judge(self.project.root(), change, lesson, &found);
            let accepted = self.ask_reviewer(begun, request, accepted).await?;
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
        begun: &BegunCheck,
        request: String,
        read: impl Fn(&str) -> Option<T>,
    ) -> Result<T> {
        let said = async {
            let agent = self.current_agent().await?;
            let made = agent.create().await?;
            let session = made.id.clone();
            {
                let mut state = self.state();
                if !state.is_under_way(begun) {
                    return Ok(None);
                }
                // Before the session is ready, so that it is never taken for one of a conversation.
                let (check, session) = (begun.check, Some(session.clone()));
                state.checks.insert(begun.id.clone(), Checking::Running { check, session, answer: Answer::default() });
            }
            self.prepare(&agent, made).await?;
            {
                let mut state = self.state();
                if !state.is_under_way(begun) {
                    state.open.remove(&session);
                    return Ok(None);
                }
            }
            let ended = timeout(LIMIT, agent.prompt(&session, request)).await;
            if ended.is_err() {
                agent.cancel(&session).ok(); // The limit is what went wrong.
            }
            let mut state = self.state();
            state.open.remove(&session);
            let ended = ended.map_err(|_| Error::AgentTimeout(agent.kind().name.clone()))??;
            if !state.is_under_way(begun) {
                return Ok(None);
            }
            Ok::<_, Error>(match (ended, state.checks.get(&begun.id)) {
                (StopReason::EndTurn, Some(Checking::Running { answer, .. })) => Some(answer.text()),
                _ => None,
            })
        };
        said.await?.as_deref().and_then(read).ok_or(Error::CheckUnfinished)
    }
}

const SAYS: &str = "SAYS:";
const BECAUSE: &str = "WRONG BECAUSE:";
const INSTEAD: &str = "INSTEAD:";

/// What stands after a marker. Agents that write Chinese may use its wide colon.
fn after_marker<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(marker.trim_end_matches(':'))?;
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;
    Some(rest.trim_start_matches("**"))
}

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
            .find_map(|(index, marker)| Some((index, after_marker(plain, marker)?)));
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
        if let (Some(at), Some(last)) = (part, found.last_mut()) {
            if at == 2 && line.trim().is_empty() && !last[at].trim().is_empty() {
                part = None; // What follows is no longer the new text.
                continue;
            }
            let part = at;
            last[part].push_str(line);
            last[part].push('\n');
        }
    }
    if found.is_empty() {
        let line = |line: &str| line.trim_end_matches(['*', '.', '。', '！', ' ']).to_lowercase();
        let all_right =
            answer.lines().map(line).any(|line| line.ends_with("all right") && !line.ends_with("not all right"));
        return all_right.then(Vec::new);
    }
    // A part may be missing. Without the new text, the old one would be deleted.
    found.retain(|parts| parts.iter().all(|part| !part.trim().is_empty()));
    if found.is_empty() {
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
    Some(corrections.filter(|found| found.says != found.instead).collect())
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
    [('"', '"'), ('“', '”'), ('「', '」')]
        .iter()
        .find_map(|(open, close)| text.strip_prefix(*open)?.strip_suffix(*close))
}

/// Puts the corrections into the lesson, except those that would break a diagram or link to nothing.
fn apply(lesson: &str, corrections: &mut [Correction], has_code: impl Fn(&str) -> bool) -> String {
    let mut text = lesson.to_owned();
    for correction in corrections {
        let Correction { says, instead, applied, .. } = correction;
        let better = text.replace(says.as_str(), instead);
        let links_work = links_of(&better).all(|link| links_of(&text).any(|old| old == link) || has_code(link));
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
        assert_eq!(read("This is not all right."), None);
        assert_eq!(read("SAYS: a\nWRONG BECAUSE: b"), None, "nothing to put there");
        let found = read("SAYS: a\nWRONG BECAUSE: b\nINSTEAD: c\n\nI read every file.").unwrap();
        assert_eq!(found[0].instead, "c");
    }

    #[test]
    fn reads_corrections_in_the_quotation_marks_of_traditional_chinese() {
        let mut found =
            read("SAYS: 「點**儲存**。」\nWRONG BECAUSE: 按鈕上寫的是「記一筆」。\nINSTEAD: 「點**記一筆**。」")
                .unwrap();
        assert_eq!(apply("先填金額，點**儲存**。", &mut found, |_| true), "先填金額，點**記一筆**。");
    }

    #[test]
    fn reads_chinese_corrections() {
        let mut found =
            read("SAYS: 点**保存**。\nWRONG BECAUSE: 按钮上写的是“记一笔”。\nINSTEAD: 点**记一笔**。").unwrap();
        assert_eq!(apply("先填金额，点**保存**。", &mut found, |_| true), "先填金额，点**记一笔**。");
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
    fn what_changes_during_a_check_counts_as_changed() {
        let folder = tempfile::tempdir().unwrap();
        let write = |code: &str| std::fs::write(folder.path().join("a.rs"), code).unwrap();
        write("fn a() {\n    b()\n}\n");
        let project = Project::open(folder.path()).unwrap();
        let lesson = "See [a](a.rs:1).".to_owned();
        // From before the app kept what the code was like.
        let begun = BegunCheck { check: Uuid::new_v4(), id: "lesson".into(), lesson, is_new: false, seen: None };
        let current = begun.look(&project);
        write("fn a() {\n    c()\n}\n");
        let checked = begun.finish(&project, current, Vec::new());
        let (_, since) = checked.seen.unwrap().compare(&mut Files::new(&project), &checked.text);
        assert_eq!(since.changed, ["a.rs:1"]);
    }

    #[test]
    fn a_correction_never_breaks_a_diagram() {
        let lesson = "```mermaid\nflowchart TD\n  A[\"Ask\"]\n  click A \"a.rs:1\"\n```";
        let mut found = read("SAYS: A[\"Ask\"]\nWRONG BECAUSE: x\nINSTEAD: A[ask(b)]").unwrap();
        assert_eq!(apply(lesson, &mut found, |_| true), lesson);
        assert!(!found[0].applied);
    }
}

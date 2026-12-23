//! The list of lessons. The agent writes it as a fenced `course` block in an answer, which every
//! agent can do, and the app takes the block out before the learner sees the answer.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// The id of the first lesson, which starts before the agent has named it.
pub(crate) const FIRST_LESSON: &str = "lesson";
const FENCE: &str = "```";
const LANGUAGE: &str = "course";

/// A lesson in the course. It has started when there is a conversation with the same id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Planned {
    pub id: String,
    /// Empty until the agent has given the course.
    pub title: String,
    pub done: bool,
    /// Written, or being written, before the learner opened it.
    #[serde(default)]
    pub prepared: bool,
}

/// How far a lesson is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Progress {
    New,
    /// Being written before the learner opened it.
    Writing,
    /// Written, and not opened yet.
    Ready,
    /// The learner has opened it.
    Started,
    Done,
}

/// A lesson, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Lesson {
    pub id: String,
    /// Empty until the agent has given the course.
    pub title: String,
    pub progress: Progress,
}

impl Planned {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self { id: id.into(), title: title.into(), done: false, prepared: false }
    }
}

/// Separates what the learner reads from the lesson titles in a `course` block.
///
/// A block that is still being written is left out of the text, but has no titles yet.
pub(crate) fn split(text: &str) -> (String, Option<Vec<String>>) {
    let mut lines = text.lines().peekable();
    let mut shown: Vec<&str> = Vec::new();
    while let Some(line) = lines.next() {
        let language = line.trim().strip_prefix(FENCE).map(str::trim);
        // Some agents put the word on the line after the fence.
        let below = language == Some("") && lines.next_if(|next| next.trim() == LANGUAGE).is_some();
        if below || language == Some(LANGUAGE) {
            break;
        }
        shown.push(line);
    }
    let mut titles: Vec<String> = Vec::new();
    let mut complete = false;
    for line in lines.by_ref() {
        let line = line.trim();
        // A blank line also ends the list, so that a forgotten fence can't swallow the lesson.
        if line.starts_with(FENCE) || (line.is_empty() && !titles.is_empty()) {
            complete = true;
            break;
        }
        let title = without_number(line);
        if !title.is_empty() && !titles.iter().any(|other| same(other, title)) {
            titles.push(title.to_owned());
        }
    }
    shown.extend(lines);
    (shown.join("\n"), Some(titles).filter(|titles| complete && !titles.is_empty()))
}

/// The title in a lesson's heading, without its number.
pub(crate) fn title_in(lesson: &str) -> Option<String> {
    let heading = lesson.lines().find_map(|line| line.strip_prefix("# "))?;
    let title = match heading.split_once(": ") {
        Some((number, title)) if number.trim().starts_with("Lesson ") => title,
        _ => heading,
    };
    Some(title.replace('`', "").trim().to_owned()).filter(|title| !title.is_empty())
}

/// Removes the `2.` or `-` that agents like to put before a title.
fn without_number(line: &str) -> &str {
    let rest = line.trim_start_matches(|character: char| character.is_ascii_digit());
    let marker = if rest.len() < line.len() { [". ", ") "] } else { ["- ", "* "] };
    marker.iter().find_map(|marker| rest.strip_prefix(marker)).unwrap_or(line).trim()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Replaces the course with a new list of titles. Lessons that are still in the list keep their
/// conversation, and lessons that have started stay even when the agent left them out.
pub(crate) fn revise(course: &mut Vec<Planned>, titles: Vec<String>, has_started: impl Fn(&str) -> bool) {
    let mut old: Vec<(usize, Planned)> = std::mem::take(course).into_iter().enumerate().collect();
    for title in titles {
        let known = old.iter().position(|(_, lesson)| same(&lesson.title, &title));
        let known = known.or_else(|| old.iter().position(|(_, lesson)| lesson.title.is_empty()));
        course.push(match known {
            Some(at) => Planned { title, ..old.remove(at).1 },
            None => Planned::new(Uuid::new_v4(), title),
        });
    }
    for (at, lesson) in old {
        if has_started(&lesson.id) {
            course.insert(at.min(course.len()), lesson);
        }
    }
}

pub(crate) fn titles(course: &[Planned]) -> Vec<String> {
    course.iter().map(|lesson| lesson.title.clone()).filter(|title| !title.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(titles: &[&str]) -> Vec<String> {
        titles.iter().map(|title| (*title).to_owned()).collect()
    }

    #[test]
    fn takes_the_course_out_of_an_answer() {
        let (text, titles) = split("Hello.\n```course\n1. What is it?\n- 3 ways in\n3 ways in\n```\n# Lesson 1");
        assert_eq!(text, "Hello.\n# Lesson 1");
        assert_eq!(titles.unwrap(), ["What is it?", "3 ways in"]);
        assert_eq!(split("```rust\nfn main() {}\n```"), ("```rust\nfn main() {}\n```".into(), None));
    }

    #[test]
    fn finds_a_course_named_below_its_fence() {
        let (text, titles) = split("```\ncourse\nWhat is it?\n```\n\n# Lesson 1");
        assert_eq!((text.as_str(), titles), ("\n# Lesson 1", Some(owned(&["What is it?"]))));
        assert_eq!(split("```\nof course\n```"), ("```\nof course\n```".into(), None));
    }

    #[test]
    fn finds_the_title_of_a_lesson() {
        assert_eq!(title_in("Hello.\n# Lesson 1: What does `add` do?\n\nIt adds.").unwrap(), "What does add do?");
        assert_eq!(title_in("# Money: who pays?").unwrap(), "Money: who pays?");
        assert_eq!(title_in("No heading"), None);
    }

    #[test]
    fn an_unfinished_course_is_hidden_but_never_the_lesson_after_it() {
        assert_eq!(split("Hello.\n```course\nWhat is"), ("Hello.".into(), None));
        assert_eq!(split("```course\n\nOne\n\n# Lesson 1"), ("# Lesson 1".into(), Some(owned(&["One"]))));
    }

    #[test]
    fn a_new_list_keeps_the_lessons_that_have_started() {
        let mut course = vec![Planned::new(FIRST_LESSON, "")];
        let started = |id: &str| id == FIRST_LESSON;
        revise(&mut course, owned(&["One", "Two", "Three"]), started);
        assert_eq!(course[0], Planned::new(FIRST_LESSON, "One"));
        let two = course[1].id.clone();

        revise(&mut course, owned(&["Extra", "two"]), started);
        assert_eq!(titles(&course), ["One", "Extra", "two"]);
        assert_eq!((course[0].id.as_str(), &course[2].id), (FIRST_LESSON, &two));
    }
}

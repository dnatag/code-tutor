//! The list of lessons. The agent writes it as a fenced `course` block in an answer, which every
//! agent can do, and the app takes the block out before the learner sees the answer.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// The id of the first lesson, which starts before the agent has named it.
pub(crate) const FIRST_LESSON: &str = "lesson";
const FENCE: &str = "```";
const LANGUAGE: &str = "course";
const BEFORE_WHY: &str = " | ";
const LEFT_OUT: &str = "left out:";

/// A lesson in the course. It has started when there is a conversation with the same id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Planned {
    pub id: String,
    /// Empty until the agent has given the course.
    pub title: String,
    /// Why this is worth a lesson. Empty until the agent has said so.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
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
    /// Why this is worth a lesson. May be empty.
    pub why: String,
    pub progress: Progress,
}

impl Planned {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self { id: id.into(), title: title.into(), why: String::new(), done: false, prepared: false }
    }

    /// The lesson as in a `course` block.
    pub fn line(&self) -> String {
        if self.why.is_empty() { self.title.clone() } else { format!("{}{BEFORE_WHY}{}", self.title, self.why) }
    }
}

/// What the agent wrote in a `course` block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Outline {
    pub lessons: Vec<Chosen>,
    /// Parts of the project without a lesson. None when the agent didn't say.
    pub left_out: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub title: String,
    /// May be empty.
    pub why: String,
}

/// Separates what the learner reads from what is in a `course` block.
///
/// A block that is still being written is left out of the text, but has no lessons yet.
pub(crate) fn split(text: &str) -> (String, Option<Outline>) {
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
    let mut outline = Outline::default();
    let mut complete = false;
    while let Some(line) = lines.next() {
        let line = line.trim();
        // A blank line also ends the list, so that a forgotten fence can't swallow the lesson.
        let mut goes_on = || lines.peek().is_some_and(|next| next.trim() == FENCE || left_out(next).is_some());
        if line.starts_with(FENCE) || (line.is_empty() && !outline.lessons.is_empty() && !goes_on()) {
            complete = true;
            break;
        }
        if let Some(part) = left_out(line) {
            let parts = outline.left_out.get_or_insert_default();
            // So that the agent can say that there is nothing any more.
            if !part.is_empty() && !same(part.trim_end_matches('.'), "nothing") {
                parts.push(part.to_owned());
            }
            continue;
        }
        let line = without_number(line);
        let (title, why) = line.split_once(BEFORE_WHY).unwrap_or((line, ""));
        let (title, why) = (title.trim(), why.trim());
        if !title.is_empty() && !outline.lessons.iter().any(|other| same(&other.title, title)) {
            outline.lessons.push(Chosen { title: title.to_owned(), why: why.to_owned() });
        }
    }
    shown.extend(lines);
    (shown.join("\n"), Some(outline).filter(|outline| complete && !outline.lessons.is_empty()))
}

/// The part of the project in a line that begins with `LEFT OUT:`.
fn left_out(line: &str) -> Option<&str> {
    let line = without_number(line.trim());
    let (start, part) = line.split_at_checked(LEFT_OUT.len())?;
    start.eq_ignore_ascii_case(LEFT_OUT).then(|| part.trim())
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

/// Replaces the course with a new list. Lessons that are still in the list keep their
/// conversation, and lessons that have started stay even when the agent left them out.
pub(crate) fn revise(course: &mut Vec<Planned>, lessons: Vec<Chosen>, has_started: impl Fn(&str) -> bool) {
    let mut old: Vec<(usize, Planned)> = std::mem::take(course).into_iter().enumerate().collect();
    for Chosen { title, why } in lessons {
        let known = old.iter().position(|(_, lesson)| same(&lesson.title, &title));
        let known = known.or_else(|| old.iter().position(|(_, lesson)| lesson.title.is_empty()));
        course.push(match known {
            Some(at) => {
                let old = old.remove(at).1;
                let why = if why.is_empty() { old.why } else { why };
                Planned { title, why, ..old }
            }
            None => Planned { why, ..Planned::new(Uuid::new_v4(), title) },
        });
    }
    for (at, lesson) in old {
        if has_started(&lesson.id) {
            course.insert(at.min(course.len()), lesson);
        }
    }
}

/// What a session is told about the course, to know when it has to hear about it again.
pub(crate) fn told(course: &[Planned]) -> Vec<String> {
    let named = course.iter().filter(|lesson| !lesson.title.is_empty());
    named.map(|lesson| format!("{}{BEFORE_WHY}{}", lesson.title, lesson.why)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(lessons: &[(&str, &str)]) -> Vec<Chosen> {
        lessons.iter().map(|(title, why)| Chosen { title: (*title).into(), why: (*why).into() }).collect()
    }

    fn list(titles: &[&str]) -> Option<Outline> {
        let lessons = titles.iter().map(|title| (*title, "")).collect::<Vec<_>>();
        Some(Outline { lessons: chosen(&lessons), left_out: None })
    }

    #[test]
    fn takes_the_course_out_of_an_answer() {
        let (text, outline) = split("Hello.\n```course\n1. What is it?\n- 3 ways in\n3 ways in\n```\n# Lesson 1");
        assert_eq!(text, "Hello.\n# Lesson 1");
        assert_eq!(outline, list(&["What is it?", "3 ways in"]));
        assert_eq!(split("```rust\nfn main() {}\n```"), ("```rust\nfn main() {}\n```".into(), None));
    }

    #[test]
    fn finds_a_course_named_below_its_fence() {
        let (text, outline) = split("```\ncourse\nWhat is it?\n```\n\n# Lesson 1");
        assert_eq!((text.as_str(), outline), ("\n# Lesson 1", list(&["What is it?"])));
        assert_eq!(split("```\nof course\n```"), ("```\nof course\n```".into(), None));
    }

    #[test]
    fn finds_the_reasons_and_what_is_left_out() {
        let text = "```course\n1. Who may write? | A mistake there loses data.\nWho calls it?\n\nLEFT OUT: The colours. Nothing \
                    depends on them.\n- Left out: Old imports\n```\nDone";
        let (text, outline) = split(text);
        let outline = outline.unwrap();
        assert_eq!(text, "Done");
        assert_eq!(
            outline.lessons,
            chosen(&[("Who may write?", "A mistake there loses data."), ("Who calls it?", "")])
        );
        assert_eq!(outline.left_out.unwrap(), ["The colours. Nothing depends on them.", "Old imports"]);
        let nothing = split("```course\nOne\nLEFT OUT: nothing.\n```").1.unwrap();
        assert_eq!(nothing.left_out, Some(Vec::new()));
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
        assert_eq!(split("```course\n\nOne\n\n# Lesson 1"), ("# Lesson 1".into(), list(&["One"])));
    }

    #[test]
    fn a_new_list_keeps_the_lessons_that_have_started() {
        let mut course = vec![Planned::new(FIRST_LESSON, "")];
        let started = |id: &str| id == FIRST_LESSON;
        revise(&mut course, chosen(&[("One", "first"), ("Two", "second"), ("Three", "")]), started);
        assert_eq!(course[0], Planned { why: "first".into(), ..Planned::new(FIRST_LESSON, "One") });
        let two = course[1].id.clone();

        revise(&mut course, chosen(&[("Extra", ""), ("two", "")]), started);
        assert_eq!(
            told(&course),
            ["One | first", "Extra | ", "two | second"],
            "a reason stays until there is a new one"
        );
        assert_eq!((course[0].id.as_str(), &course[2].id), (FIRST_LESSON, &two));
    }
}

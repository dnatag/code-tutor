//! What the agent is told besides the learner's own words.

use std::path::Path;

use crate::course::{self, Planned};
use crate::project::with_slashes;
use crate::store::{Lines, Message, Speaker};

const SKILL: &str = include_str!("../../../skill/SKILL.md");
const EXAMPLE: &str = include_str!("../../../skill/example.md");
const MAX_HISTORY: usize = 40_000;
const UNKNOWN_BACKGROUND: &str =
    "They haven't said what they know. Don't ask, and don't assume a language: compare with everyday things.";

pub(crate) const SIDE_RULES: &str = "\n\n(From the code-tutor app: this is a side question, shown directly under \
    these lines in the code. Answer only this. Do not start with a link to these lines, do not continue the course, \
    and do not touch the notes.)";

/// Everything an agent needs to know at the start of a session.
pub(crate) fn instructions(root: &Path, notes_file: &Path, background: &str) -> String {
    let skill = SKILL.splitn(3, "---\n").last().unwrap_or(SKILL); // Without the skill's own header.
    let (root, notes_file) = (with_slashes(root), with_slashes(notes_file));
    [
        "Follow these teaching instructions for this whole conversation.",
        skill,
        "The example.md that the instructions mention is included here, so don't look for it:",
        EXAMPLE,
        &format!("The learner's background, already read for you: {}", known(background)),
        &format!(
            "You are running inside the code-tutor app, with the code of {root} open beside this chat. The project is \
             read-only. Use your file reading and search tools rather than a shell, and take line numbers from their \
             output. The only file you can write is this project's notes file, {notes_file}. Reply with the lesson or \
             answer only: no remarks about what you are about to read."
        ),
    ]
    .join("\n\n")
}

const COURSE_BLOCK: &str = "You set the list with a fenced code block in the language `course`: three backticks and \
    the word course on the first line, then one lesson per line in teaching order, then three backticks. Write only \
    the question each lesson answers, without a number. The app takes the block out of your message and updates the \
    list, so always write something else too, never mention the block, and don't list the course in the text.";

/// How a lesson's session should treat the course, with the course as it is now.
pub(crate) fn course_rules(course: &[Planned]) -> String {
    let lessons = course.iter().filter(|lesson| !lesson.title.is_empty()).enumerate().map(|(index, lesson)| {
        let done = if lesson.done { " (finished)" } else { "" };
        format!("{}. {}{done}", index + 1, lesson.title)
    });
    let lessons = lessons.collect::<Vec<_>>().join("\n");
    if lessons.is_empty() {
        return first_lesson_rules();
    }
    format!(
        "(From the code-tutor app.) The app shows the course as a list, and every lesson has its own page and its own \
         chat. This chat is for one lesson only. When it is finished, say so in one short sentence and stop: the \
         learner opens the next lesson with a button. Never teach the next lesson here, not even when they ask for it \
         here; point them to the button.\n\n{COURSE_BLOCK}\n\n\
         Send a new list only if the learner asks for something the course lacks, or if you find that a coming lesson \
         is wrong. Give the whole list, and keep the lines of all other lessons exactly as they are.\n\n\
         Other lessons save to the same notes file, so read it again before you change it.\n\n\
         The course now:\n\n{lessons}"
    )
}

/// The learner is waiting for this one, so everything that can wait is left for [`plan`].
fn first_lesson_rules() -> String {
    format!(
        "(From the code-tutor app.) The app shows the course as a list, and every lesson has its own page and its own \
         chat. There is no course yet. The learner is waiting, so teach the first lesson right away and don't plan \
         the others: the app asks for them while the learner reads. This replaces what the instructions say about \
         listing a course and about notes for this first message.\n\n\
         The first lesson follows the most ordinary use of the project from beginning to end. Read only what it \
         needs: the README, the entry point and the few files that it passes through. Don't read or write the \
         notes.\n\n{COURSE_BLOCK}\n\nBegin this message with a block of one line, for this lesson."
    )
}

/// Asks for the rest of the course, while the learner reads the first lesson.
pub(crate) fn plan(course: &[Planned]) -> String {
    let lessons = course::titles(course).join("\n");
    format!(
        "(From the code-tutor app: the learner is reading the lesson and won't see this message or your answer. Don't \
         teach and don't speak to them.) Choose the lessons that come after what they have now. Read the design \
         documents and enough of the main parts to know what matters most, and check the documents against the code. \
         A course has 5 to 8 lessons in all, or fewer for a tiny project. Each one is a question, and each builds on \
         the last.\n\n{COURSE_BLOCK}\n\n\
         Save the course in the notes, then answer with the block for the whole course and the word Done. The block \
         starts with what they have now, exactly as it is here:\n\n{lessons}\n\nPlan the rest of the course."
    )
}

/// Asks for a lesson that the learner hasn't opened yet.
pub(crate) fn ahead(request: &str) -> String {
    format!(
        "(From the code-tutor app: you are writing this lesson while the learner still reads the one before it. They \
         will open it when they are ready. Don't say where they stopped, and don't change the notes in this \
         message.)\n\n{request}"
    )
}

pub(crate) fn teach(number: usize, title: &str) -> String {
    format!("Teach me lesson {number}: {title}")
}

/// Told to a session that started before the learner changed their background.
pub(crate) fn background_changed(background: &str) -> String {
    format!(
        "(From the code-tutor app: the learner changed their background. Use this from now on, without mentioning \
         it: {})",
        known(background)
    )
}

fn known(background: &str) -> &str {
    if background.is_empty() { UNKNOWN_BACKGROUND } else { background }
}

/// The end of a conversation, for an agent that wasn't there.
pub(crate) fn history(messages: &[Message]) -> String {
    let said = messages.iter().map(|message| {
        let speaker = match message.from {
            Speaker::You => "LEARNER",
            Speaker::Tutor => "TUTOR",
        };
        format!("{speaker}:\n{}", message.text)
    });
    let all = said.collect::<Vec<_>>().join("\n\n");
    let start = all.ceil_char_boundary(all.len().saturating_sub(MAX_HISTORY));
    all[start..].to_owned()
}

pub(crate) fn about_lines(root: &Path, lines: &Lines) -> String {
    let Lines { path, start, end, quote } = lines;
    // The fence must be longer than any run of backticks in the code.
    let longest = quote.split(|character| character != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    let range = if start == end { format!("line {start}") } else { format!("lines {start} to {end}") };
    format!(
        "{}, {range}, as the learner sees them:\n{fence}\n{quote}\n{fence}\nThe file may have changed since. If \
         these lines are different there now, explain the ones above and say so in one sentence.",
        with_slashes(&root.join(path))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_leave_out_the_skill_header() {
        let text = instructions(Path::new("/p"), Path::new("/n/p.md"), "Python");
        assert!(!text.contains("description: Teaches"));
        assert!(text.contains("# Code tutor"));
        assert!(text.contains("already read for you: Python"));
        assert!(instructions(Path::new("/p"), Path::new("/n/p.md"), "").contains(UNKNOWN_BACKGROUND));
    }

    #[test]
    fn the_course_is_numbered_and_shows_what_is_finished() {
        let mut course = [Planned::new("a", "What is it?"), Planned::new("b", "Who calls it?")];
        course[0].done = true;
        assert!(course_rules(&course).ends_with("1. What is it? (finished)\n2. Who calls it?"));
        assert!(course_rules(&[Planned::new("a", "")]).contains("There is no course yet"));
    }

    #[test]
    fn quoted_code_cannot_close_its_fence() {
        let lines = |quote: &str| Lines { path: "a.md".into(), start: 1, end: 2, quote: quote.into() };
        assert!(
            about_lines(Path::new("/p"), &lines("a"))
                .starts_with("/p/a.md, lines 1 to 2, as the learner sees them:\n```\na\n```\n")
        );
        assert!(about_lines(Path::new("/p"), &lines("````js")).contains("\n`````\n````js\n`````"));
    }

    #[test]
    fn a_long_history_keeps_its_end() {
        let messages = [Message { from: Speaker::Tutor, text: "é".repeat(MAX_HISTORY) }];
        assert!(history(&messages).len() <= MAX_HISTORY);
        assert_eq!(history(&[Message { from: Speaker::You, text: "Hi".into() }]), "LEARNER:\nHi");
    }
}

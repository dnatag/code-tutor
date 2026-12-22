//! What the agent is told besides the learner's own words.

use std::path::Path;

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
    let (root, notes_file) = (root.display(), notes_file.display());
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
    format!("{}, {range}:\n{fence}\n{quote}\n{fence}", root.join(path).display())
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
    fn quoted_code_cannot_close_its_fence() {
        let lines = |quote: &str| Lines { path: "a.md".into(), start: 1, end: 2, quote: quote.into() };
        assert!(about_lines(Path::new("/p"), &lines("a")).starts_with("/p/a.md, lines 1 to 2:\n```\na"));
        assert!(about_lines(Path::new("/p"), &lines("````js")).contains("\n`````\n````js\n`````"));
    }

    #[test]
    fn a_long_history_keeps_its_end() {
        let messages = [Message { from: Speaker::Tutor, text: "é".repeat(MAX_HISTORY) }];
        assert!(history(&messages).len() <= MAX_HISTORY);
        assert_eq!(history(&[Message { from: Speaker::You, text: "Hi".into() }]), "LEARNER:\nHi");
    }
}

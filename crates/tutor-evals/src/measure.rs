//! What is measured, and everything about it that can be counted without asking a model.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::record::{ROOT, Record};

/// Which way is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Better {
    More,
    Less,
    /// Only shown, because neither is better in itself.
    Neither,
}

/// Everything that is measured, in the order in which it is shown.
pub const MEASURES: [(&str, Better); 37] = [
    ("runs that failed", Better::Less),
    ("choice: critical parts taught, %", Better::More),
    ("choice: critical parts taught or offered, %", Better::More),
    ("choice: lessons on minor parts", Better::Less),
    ("choice: lessons that repeat another", Better::Less),
    ("choice: lessons", Better::Neither),
    ("choice: lessons without a reason", Better::Less),
    ("facts: wrong in the lessons", Better::Less),
    ("facts: wrong in the reasons", Better::Less),
    ("facts: wrong in the explanation", Better::Less),
    ("facts: corrected by the app", Better::Neither),
    ("facts: links that lead nowhere", Better::Less),
    ("facts: quoted lines that aren't there", Better::Less),
    ("learner: explained but already known", Better::Less),
    ("learner: new and not explained", Better::Less),
    ("form: words in a lesson", Better::Neither),
    ("form: lessons over a limit", Better::Less),
    ("form: lessons without a question", Better::Less),
    ("form: code names in the text", Better::Less),
    ("form: words in the explanation", Better::Neither),
    ("form: no diagram when asked", Better::Less),
    ("time: seconds to the first lesson", Better::Less),
    ("time: seconds to the course", Better::Less),
    ("form: words around the diagram", Better::Neither),
    ("lab: experiments suggested", Better::Neither),
    ("lab: different kinds suggested", Better::More),
    ("lab: poor suggestions", Better::Less),
    ("lab: suggestions that are too long", Better::Less),
    ("lab: code names in the suggestions", Better::Less),
    ("lab: wrong in the answers", Better::Less),
    ("lab: answers without a diff", Better::Less),
    ("lab: words in an answer", Better::Neither),
    ("lab: answers over a limit", Better::Less),
    ("lab: links to the code", Better::Neither),
    ("lab: links that lead nowhere", Better::Less),
    ("lab: results not in the notes", Better::Less),
    ("lab: seconds to the suggestions", Better::Less),
];

pub type Values = BTreeMap<String, f64>;

/// `skill/SKILL.md` has these limits.
const MOST_WORDS: usize = 350;
const MOST_LINKS: usize = 6;
/// The language of a diagram that the app has read and can draw. One that it can't read is not in the answer.
const DRAWN: &str = "diagram";

pub static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\]\((/[^)\s]+?):(\d+)(?:-\d+)?\)"));
static TARGET: LazyLock<Regex> = LazyLock::new(|| pattern(r"\]\([^)]*\)"));
/// A name from the code in the text, such as `begin_ahead`, `Tutor::open` or `sendAll()`.
pub static NAME: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"`[A-Za-z_][\w.]*(?:_\w+|::\w+|\(\)|[a-z][A-Z]\w*)[\w.:]*(?:\(\))?`"));

#[expect(clippy::expect_used, reason = "the patterns are constants, and the tests use each of them")]
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the pattern is valid")
}

/// A text, taken apart.
#[derive(Debug, Default)]
pub struct Parts<'a> {
    prose: Vec<&'a str>,
    /// The lines of code blocks, without diagrams.
    code: Vec<&'a str>,
    diagrams: usize,
}

impl<'a> Parts<'a> {
    pub fn of(text: &'a str) -> Self {
        let mut parts = Self::default();
        let mut block = None;
        for line in text.lines() {
            match (line.trim().strip_prefix("```"), block) {
                (Some(language), None) => {
                    block = Some(language.trim());
                    parts.diagrams += usize::from(language.trim() == DRAWN);
                }
                (Some(_), Some(_)) => block = None,
                (None, None) => parts.prose.push(line),
                (None, Some("mermaid" | DRAWN)) => {}
                (None, Some(_)) => parts.code.push(line),
            }
        }
        parts
    }

    pub fn words(&self) -> usize {
        let text = self.prose.join("\n");
        let text = TARGET.replace_all(&text, "");
        text.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).count()
    }
}

/// The links in a text that lead nowhere, and the quoted lines that are in none of the files it links to.
fn untrue_places(text: &str, root: &Path) -> (Vec<String>, Vec<String>) {
    let mut lost = Vec::new();
    let mut linked = Vec::new();
    for link in LINK.captures_iter(text) {
        let inside = link[1].strip_prefix(ROOT).unwrap_or("").trim_start_matches('/').to_owned();
        let file = std::fs::read_to_string(root.join(&inside)).unwrap_or_default();
        let number: usize = link[2].parse().unwrap_or(0);
        if inside.is_empty() || number == 0 || file.lines().count() < number {
            lost.push(link[0].to_owned());
        }
        linked.push(file);
    }
    let one_space = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    let real: Vec<String> = linked.iter().flat_map(|file| file.lines().map(one_space)).collect();
    let quoted = Parts::of(text).code.into_iter().map(one_space);
    let made_up = quoted.filter(|line| {
        let is_cut = line.is_empty() || line.contains("...") || line.contains('…');
        !is_cut && !real.iter().any(|other| other.contains(line.as_str()))
    });
    (lost, made_up.collect())
}

/// The links in a text that lead nowhere.
pub fn lost_links(text: &str, root: &Path) -> Vec<String> {
    untrue_places(text, root).0
}

/// Everything that can be counted. `root` is the project's folder.
pub fn count(record: &Record, root: &Path) -> Values {
    let mut values = Values::new();
    let mut set = |name: &str, value: f64| {
        values.insert(name.to_owned(), value);
    };
    set("runs that failed", number(usize::from(record.problem.is_some())));
    if record.problem.is_some() {
        return values;
    }
    let lessons: Vec<_> = record.lessons.iter().map(|lesson| (lesson, Parts::of(&lesson.text))).collect();
    let words: Vec<usize> = lessons.iter().map(|(_, parts)| parts.words()).collect();
    let over = lessons
        .iter()
        .zip(&words)
        .filter(|((lesson, _), words)| **words > MOST_WORDS || LINK.captures_iter(&lesson.text).count() > MOST_LINKS);
    let asks = |parts: &Parts<'_>| parts.prose.iter().rev().take(12).any(|line| line.contains('?'));
    set("choice: lessons", number(record.course.len()));
    set("choice: lessons without a reason", number(record.course.iter().filter(|one| one.why.is_empty()).count()));
    set("form: words in a lesson", number(words.iter().sum()) / number(words.len().max(1)));
    set("form: lessons over a limit", number(over.count()));
    set("form: lessons without a question", number(lessons.iter().filter(|(_, parts)| !asks(parts)).count()));
    let names = lessons.iter().map(|(_, parts)| NAME.find_iter(&parts.prose.join("\n")).count());
    set("form: code names in the text", number(names.sum()));
    set("form: words in the explanation", number(Parts::of(&record.explanation).words()));
    let diagram = Parts::of(&record.diagram);
    set("form: no diagram when asked", number(usize::from(diagram.diagrams == 0)));
    set("form: words around the diagram", number(diagram.words()));
    set("time: seconds to the first lesson", record.seconds_to_lesson.round());
    set("time: seconds to the course", record.seconds_to_course.round());
    set("facts: corrected by the app", number(record.lessons.iter().filter_map(|lesson| lesson.corrected).sum()));
    let texts = record.lessons.iter().map(|lesson| &lesson.text).chain([&record.explanation]);
    let (lost, made_up): (Vec<_>, Vec<_>) = texts.map(|text| untrue_places(text, root)).unzip();
    set("facts: links that lead nowhere", number(lost.concat().len()));
    set("facts: quoted lines that aren't there", number(made_up.concat().len()));
    values
}

#[expect(clippy::cast_precision_loss, reason = "nothing here is counted into the billions")]
pub fn number(count: usize) -> f64 {
    count as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Chosen, Written};

    const LESSON: &str = "# Lesson\n\nIt calls `begin_ahead` in Python. [a.rs:2](/project/a.rs:2)\n\n\
        ```rust\nfn  main() {}\n// ...\nfn gone() {}\n```\n\nWhat happens next?";

    fn record() -> Record {
        let lesson = Written { title: "Lesson".to_owned(), text: LESSON.to_owned(), corrected: Some(2) };
        Record {
            course: vec![Chosen { title: "Lesson".to_owned(), why: String::new() }],
            lessons: vec![lesson],
            diagram: "Here:\n\n```diagram\n{}\n```".to_owned(),
            ..Record::default()
        }
    }

    #[test]
    fn counts_what_is_wrong_in_a_lesson() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rs"), "// a\nfn main() {}\n").unwrap();
        let values = count(&record(), folder.path());
        assert_eq!(values["facts: links that lead nowhere"], 0.0);
        assert_eq!(values["facts: quoted lines that aren't there"], 1.0);
        assert_eq!(values["form: code names in the text"], 1.0);
        assert_eq!(values["form: words in a lesson"], 10.0);
        assert_eq!(values["form: lessons without a question"], 0.0);
        assert_eq!(values["form: no diagram when asked"], 0.0);
        assert_eq!(values["choice: lessons without a reason"], 1.0);
        assert_eq!(values["facts: corrected by the app"], 2.0);
    }

    #[test]
    fn finds_links_past_the_end_and_to_missing_files() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rs"), "// a\n").unwrap();
        let text = "[a](/project/a.rs:1) [a](/project/a.rs:9) [b](/project/b.rs:1) [c](/elsewhere/a.rs:1)";
        assert_eq!(untrue_places(text, folder.path()).0.len(), 3);
    }

    #[test]
    fn a_failed_run_counts_only_as_failed() {
        let failed = Record { problem: Some("no answer".to_owned()), ..record() };
        assert_eq!(count(&failed, Path::new(".")), Values::from([("runs that failed".to_owned(), 1.0)]));
    }

    #[test]
    fn every_measure_is_in_the_list() {
        for name in count(&record(), Path::new(".")).keys() {
            assert!(MEASURES.iter().any(|(known, _)| known == name), "{name}");
        }
    }
}

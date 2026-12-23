//! Parts that act on each other in an order, such as the steps of a few lines of code.

use std::fmt::{self, Display, Formatter};

use serde::Serialize;
use ts_rs::TS;

use super::{MAX_LABEL, plain};

const MAX_PARTS: usize = 5;
const MAX_STEPS: usize = 10;
/// Every way to write an arrow. One that contains another comes first, and those that could be part of a name last.
const ARROWS: [&str; 10] = ["<<-->>", "<<->>", "-->>", "->>", "-->", "->", "--)", "-)", "--x", "-x"];

/// Who takes part, from left to right, and what happens, from top to bottom.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Sequence {
    pub parts: Vec<Part>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Part {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Step {
    pub from: String,
    /// The same part as `from` when it does something by itself.
    pub to: String,
    pub label: String,
    /// An answer to an earlier step.
    pub reply: bool,
    /// Where its code is, such as `src/a.rs:12`.
    pub link: Option<String>,
}

impl Sequence {
    /// Reads a Mermaid sequence diagram. The error says what to change, in words for the agent.
    pub(super) fn parse(source: &str) -> Result<Self, String> {
        let lines = source.lines().map(|line| without_end(line.trim()));
        let mut sequence = Self::default();
        for line in lines.filter(|line| !line.is_empty() && !line.starts_with("%%")).skip(1) {
            sequence.read(line)?;
        }
        if sequence.steps.is_empty() {
            return Err("it has no steps, such as `A->>B: Ask for the price`".into());
        }
        Ok(sequence)
    }

    fn read(&mut self, line: &str) -> Result<(), String> {
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        // Such a word can also begin the name of a part, with an arrow after it.
        let declared = rest.split(" as ").next().unwrap_or_default();
        if !["->", "-)", "--x"].iter().any(|arrow| declared.contains(arrow)) {
            match word {
                "create" => return self.read(rest.trim_start()),
                "participant" | "actor" | "boundary" | "collections" | "control" | "database" | "entity" | "queue" => {
                    let (id, label) = rest.split_once(" as ").map_or((rest, None), |(id, label)| (id, Some(label)));
                    let id = id.split_once('@').map_or(id, |(id, _)| id); // After it comes how the part looks.
                    self.add(&name(id)?, label.map(|label| plain(unquoted(label.trim()))));
                    return Ok(());
                }
                _ => {}
            }
        }
        let (who, text) = line.split_once(':').map_or((line, None), |(who, text)| (who, Some(text)));
        let arrow = ARROWS.iter().find_map(|arrow| Some((*arrow, who.split_once(arrow)?)));
        if let (Some((arrow, (from, to))), Some(text)) = (arrow, text) {
            // A plus or minus only says how long a part is busy, which isn't drawn.
            let (from, to) = (name(from)?, name(to.trim_start().trim_start_matches(['+', '-']))?);
            for id in [&from, &to] {
                self.add(id, None);
            }
            let (label, link) = split_link(text.trim());
            self.steps.push(Step { from, to, label: plain(&label), reply: arrow.contains("--"), link });
            return Ok(());
        }
        match word {
            // How it looks, or how long a part is busy.
            "activate" | "deactivate" | "autonumber" | "destroy" | "title" | "title:" => Ok(()),
            "alt" | "and" | "box" | "break" | "critical" | "else" | "end" | "loop" | "Note" | "note" | "opt"
            | "option" | "par" | "rect" => {
                Err(format!("`{word}` can't be drawn: use only parts and steps, and put a condition in a step's text"))
            }
            _ => Err(format!("in `{line}`, expected a step such as `A->>B: Ask for the price`")),
        }
    }

    /// Adds a part, or names one that is already there.
    fn add(&mut self, id: &str, label: Option<String>) {
        let label = label.filter(|label| !label.is_empty());
        match self.parts.iter_mut().find(|part| part.id == id) {
            Some(part) => part.label = label.unwrap_or_else(|| part.label.clone()),
            None => self.parts.push(Part { id: id.to_owned(), label: label.unwrap_or_else(|| id.to_owned()) }),
        }
    }

    /// Finds problems that don't stop it from being drawn, and takes out links that lead nowhere.
    pub(super) fn check(&mut self, has_code: impl Fn(&str) -> bool) -> Vec<String> {
        let mut problems = Vec::new();
        for (count, most, what) in [(self.parts.len(), MAX_PARTS, "parts"), (self.steps.len(), MAX_STEPS, "steps")] {
            if count > most {
                problems.push(format!("it has {count} {what}: keep the {most} that matter most"));
            }
        }
        for Part { id, label } in &self.parts {
            if label.chars().count() > MAX_LABEL {
                problems.push(format!("the name of part `{id}` is too long: use a few words"));
            }
        }
        for (index, step) in self.steps.iter_mut().enumerate() {
            let number = index + 1;
            if step.label.is_empty() {
                problems.push(format!("step {number} has no text"));
            }
            if step.label.chars().count() > MAX_LABEL {
                problems.push(format!("the text of step {number} is too long: use a few words"));
            }
            match &step.link {
                None if step.reply => {} // It often happens where the other part ends, without a line of its own.
                None => problems.push(format!("step {number} has no link: write its text as `[text](file:line)`")),
                Some(link) if !has_code(link) => {
                    problems.push(format!("the link `{link}` of step {number} leads to no line of code"));
                    step.link = None;
                }
                Some(_) => {}
            }
        }
        problems
    }
}

/// As Mermaid, in the form that [`Sequence::parse`] can read.
impl Display for Sequence {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let escaped = |text: &str| text.replace(';', "#59;").replace('"', "#quot;");
        writeln!(out, "sequenceDiagram")?;
        for Part { id, label } in &self.parts {
            writeln!(out, "  participant {id} as {}", escaped(label))?;
        }
        for Step { from, to, label, reply, link } in &self.steps {
            let (arrow, label) = (if *reply { "-->>" } else { "->>" }, escaped(label));
            match link {
                Some(link) => writeln!(out, "  {from}{arrow}{to}: [{label}]({link})")?,
                None => writeln!(out, "  {from}{arrow}{to}: {label}")?,
            }
        }
        Ok(())
    }
}

/// The line without a semicolon at its end, unless that belongs to one of Mermaid's codes, such as `#59;`.
fn without_end(line: &str) -> &str {
    let Some(rest) = line.strip_suffix(';') else { return line };
    let code = rest
        .rsplit_once('#')
        .is_some_and(|(_, code)| !code.is_empty() && code.chars().all(|character| character.is_ascii_alphanumeric()));
    if code { line } else { rest.trim_end() }
}

fn unquoted(text: &str) -> &str {
    text.strip_prefix('"').and_then(|text| text.strip_suffix('"')).unwrap_or(text)
}

/// The name of a part, if it can be written again without being taken for something else.
fn name(text: &str) -> Result<String, String> {
    let text = text.trim();
    let good = |character: char| character.is_alphanumeric() || matches!(character, '_' | '-' | '.' | ' ');
    if text.starts_with(|first: char| first.is_alphanumeric() || first == '_')
        && !text.ends_with('-')
        && !text.contains(" as ")
        && text.chars().all(good)
    {
        return Ok(text.to_owned());
    }
    Err(format!("`{text}` can't name a part: use a short word, and `participant A as Longer name` for the rest"))
}

/// Splits `[Save it](src/a.rs:12)` into the text and the link. Agents also write `Save it [a.rs:12](src/a.rs:12)`.
fn split_link(text: &str) -> (String, Option<String>) {
    let split = text.strip_suffix(')').and_then(|text| text.rsplit_once("]("));
    let Some((label, link)) = split else { return (text.to_owned(), None) };
    let label = match (label.strip_prefix('['), label.rsplit_once('[')) {
        (Some(label), _) => label.to_owned(),
        (None, Some((before, linked))) => format!("{before}{linked}"),
        (None, None) => return (text.to_owned(), None),
    };
    (label, Some(link.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "sequenceDiagram\n  autonumber\n  participant A as The app\n  actor D as \"Disk\"\n  \
                        A->>+D: [Read items[0]; wait](src/a.rs:1)\n  D-->>-A: The text\n  \
                        A->>A: Sort it [a.rs:2](src/a.rs:2)\n  A-)Log: [Say `done`](C:/x/b.rs:3);";

    fn steps(line: &str) -> Vec<Step> {
        Sequence::parse(&format!("sequenceDiagram\n{line}")).unwrap().steps
    }

    #[test]
    fn reads_parts_and_steps() {
        let sequence = Sequence::parse(GOOD).unwrap();
        let parts: Vec<_> = sequence.parts.iter().map(|part| (&*part.id, &*part.label)).collect();
        assert_eq!(parts, [("A", "The app"), ("D", "Disk"), ("Log", "Log")]);
        let steps: Vec<_> = sequence
            .steps
            .iter()
            .map(|step| (&*step.from, &*step.to, &*step.label, step.reply, step.link.as_deref()))
            .collect();
        assert_eq!(
            steps,
            [
                ("A", "D", "Read items[0]; wait", false, Some("src/a.rs:1")),
                ("D", "A", "The text", true, None),
                ("A", "A", "Sort it a.rs:2", false, Some("src/a.rs:2")),
                ("A", "Log", "Say done", false, Some("C:/x/b.rs:3")),
            ]
        );
    }

    #[test]
    fn reads_every_arrow() {
        for arrow in ARROWS {
            let step = steps(&format!("a-b {arrow} c-x: Go -> on")).remove(0);
            assert_eq!((&*step.from, &*step.to, &*step.label), ("a-b", "c-x", "Go -> on"), "{arrow}");
            assert_eq!(step.reply, arrow.contains("--"), "{arrow}");
        }
    }

    #[test]
    fn what_it_writes_can_be_read_again() {
        let sequence = Sequence::parse(GOOD).unwrap();
        assert_eq!(Sequence::parse(&sequence.to_string()).unwrap(), sequence);
        let mut sequence = sequence;
        sequence.parts[0].label = "\"One\" -> two: \"three\"".into();
        sequence.parts[1].label = "Done;".into();
        sequence.steps[1].label = "x = 1;".into();
        assert_eq!(Sequence::parse(&sequence.to_string()).unwrap(), sequence);
    }

    #[test]
    fn reads_every_way_to_name_a_part() {
        for line in [
            "participant D as Store",
            "database D as \"Store\"",
            "create queue D as Store;",
            "participant D@{ \"type\": \"database\" } as Store",
        ] {
            let sequence = Sequence::parse(&format!("sequenceDiagram\n{line}\nD->>D: Wait")).unwrap();
            assert_eq!(sequence.parts, [Part { id: "D".into(), label: "Store".into() }], "{line}");
        }
        assert_eq!(steps("database ->> actor: Rows")[0].from, "database");
        assert_eq!(steps("database pool-->>App: Rows")[0].from, "database pool");
    }

    #[test]
    fn says_what_is_wrong() {
        let problem = |line: &str| Sequence::parse(&format!("sequenceDiagram\n{line}")).unwrap_err();
        assert!(problem("loop Every item").contains("`loop` can't be drawn"));
        assert!(problem("Note over A,B: Both wait").contains("`Note` can't be drawn"));
        assert!(problem("A->>B").contains("expected a step"));
        assert!(problem("Store::save->>B: hi").contains("expected a step"));
        assert!(problem("save()->>B: hi").contains("can't name a part"));
        assert!(problem("A->>Read as JSON: hi").contains("can't name a part"));
        assert!(problem("participant A").contains("no steps"));
    }

    #[test]
    fn finds_what_is_missing_or_too_much() {
        let check = |line: &str| {
            let mut sequence = Sequence::parse(&format!("sequenceDiagram\n{line}")).unwrap();
            (sequence.check(|link| link != "gone:1"), sequence)
        };
        assert!(check("A->>B: [Ask](a:1)\nB-->>A: Answer").0.is_empty());
        assert!(check("A->>B: Ask").0[0].contains("step 1 has no link"));
        let (problems, sequence) = check("A->>B: [Ask](gone:1)");
        assert!(problems[0].contains("leads to no line") && sequence.steps[0].link.is_none());
        assert!(check(&"A->>B: [Ask](a:1)\n".repeat(11)).0[0].contains("11 steps"));
        assert!(check("A->>B: [x](a:1)\nC->>D: [x](a:1)\nE->>F: [x](a:1)").0[0].contains("6 parts"));
    }
}

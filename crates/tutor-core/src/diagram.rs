//! Diagrams in an answer. Agents write them in Mermaid, which they know well, and the app reads only the simple
//! ones that it can draw itself. So a mistake is found here, where the agent can still correct it, and never on the
//! page.

mod flowchart;
mod sequence;

use std::fmt::{self, Display, Formatter};

use serde::Serialize;
use ts_rs::TS;

pub use flowchart::{Arrow, BoxState, DiagramBox, Flowchart};
pub use sequence::{Part, Sequence, Step};

const OPENING: &str = "```mermaid";
const FENCE: &str = "```";
const MAX_LABEL: usize = 60;

/// The page tells them apart by their fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum Diagram {
    Flowchart(Flowchart),
    Sequence(Sequence),
}

/// Replaces every diagram in a text. `replace` gets its source, and whether it is complete.
pub(crate) fn replace(text: &str, mut replace: impl FnMut(&str, bool) -> String) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim() != OPENING {
            parts.push(line.to_owned());
            continue;
        }
        let mut complete = false;
        let source: Vec<&str> = lines
            .by_ref()
            .take_while(|line| {
                complete = line.trim() == FENCE;
                !complete
            })
            .collect();
        parts.push(replace(&source.join("\n"), complete));
    }
    parts.join("\n")
}

/// The text without `diagram` blocks of the agent's own, because the page trusts those to come from here.
fn without_drawings(text: &str) -> String {
    let lines = text.lines().map(|line| {
        let fence = ["```", "~~~"].iter().filter_map(|fence| line.find(fence)).min();
        let (before, after) = line.split_at(fence.unwrap_or(line.len()));
        let language = after.trim_start_matches(['`', '~']).trim_start();
        if language.starts_with("diagram") {
            format!("{before}{}text", &after[..after.len() - language.len()])
        } else {
            line.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The diagrams of a text for the page, which draws a `diagram` block. It is empty while the agent still writes it.
pub(crate) fn for_page(text: &str) -> String {
    replace(&without_drawings(text), |source, complete| match Diagram::parse(source) {
        Ok(mut diagram) if complete => {
            if let Diagram::Flowchart(chart) = &mut diagram {
                chart.arrows.retain(|arrow| arrow.from != arrow.to); // Not checked yet while the answer goes on.
            }
            let json = serde_json::to_string(&diagram).expect("a diagram holds only strings");
            format!("```diagram\n{json}\n```")
        }
        Err(_) if complete => format!("{OPENING}\n{source}\n{FENCE}"),
        _ => "```diagram\n```".to_owned(),
    })
}

/// A text whose diagrams have been checked.
pub(crate) struct Checked {
    pub text: String,
    /// What the agent should correct, for each diagram with a problem. The others can be drawn as they are.
    pub problems: Vec<Vec<String>>,
}

/// Checks every diagram. `has_code` says whether a link leads to code.
///
/// The text can be shown as it is: a diagram that can't be read is taken out, and so are links that lead nowhere.
pub(crate) fn check(text: &str, has_code: impl Fn(&str) -> bool) -> Checked {
    let mut problems = Vec::new();
    let text = replace(text, |source, _| match Diagram::parse(source) {
        Ok(mut diagram) => {
            let found = diagram.check(&has_code);
            if !found.is_empty() {
                problems.push(found);
            }
            format!("{OPENING}\n{diagram}{FENCE}")
        }
        Err(problem) => {
            problems.push(vec![problem]);
            String::new()
        }
    });
    Checked { text: text.trim().to_owned(), problems }
}

/// Puts corrected diagrams in the place of those with problems, in the same order.
pub(crate) fn correct(text: &str, corrections: &str, has_code: impl Fn(&str) -> bool) -> String {
    let mut better = Vec::new();
    replace(corrections, |source, _| {
        better.push(source.to_owned());
        String::new()
    });
    let mut better = better.into_iter();
    let corrected = replace(text, |source, complete| {
        let good = Diagram::parse(source).is_ok_and(|mut diagram| diagram.check(&has_code).is_empty());
        let correction = if good { None } else { better.next() };
        let correction = correction.filter(|source| Diagram::parse(source).is_ok());
        let source = correction.as_deref().unwrap_or(source);
        if complete { format!("{OPENING}\n{source}\n{FENCE}") } else { String::new() }
    });
    check(&corrected, has_code).text
}

impl Diagram {
    /// The error says what to change, in words for the agent.
    fn parse(source: &str) -> Result<Self, String> {
        let header = source.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with("%%"));
        let header = header.unwrap_or_default();
        match header.split(|character: char| character.is_whitespace() || character == ';').next() {
            Some("flowchart" | "graph") => Flowchart::parse(source).map(Self::Flowchart),
            Some("sequenceDiagram") => Sequence::parse(source).map(Self::Sequence),
            _ => Err(format!("it must start with `flowchart TD` or `sequenceDiagram`, not `{header}`")),
        }
    }

    /// Finds problems that don't stop it from being drawn, and takes out what can't be.
    fn check(&mut self, has_code: impl Fn(&str) -> bool) -> Vec<String> {
        match self {
            Self::Flowchart(chart) => chart.check(has_code),
            Self::Sequence(sequence) => sequence.check(has_code),
        }
    }
}

/// As Mermaid, in the form that [`Diagram::parse`] can read.
impl Display for Diagram {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Flowchart(chart) => chart.fmt(out),
            Self::Sequence(sequence) => sequence.fmt(out),
        }
    }
}

/// The text of a label without Mermaid's own codes.
fn plain(label: &str) -> String {
    let mut label = label.replace("#quot;", "\"").replace("#59;", ";").replace("\\n", " ").replace('`', "");
    for line_break in ["<br/>", "<br />", "<br>"] {
        label = label.replace(line_break, " ");
    }
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "flowchart TD\n  A[Open a file] --> B{Is it new?}\n  B -->|yes| C[\"Save (once)\"]:::new\n  \
                        B -- no --> A\n  click A \"src/a.rs:1\"\n  click B href \"src/a.rs:2\" \"Tip\"\n  \
                        click C \"src/b.rs:3\"";

    fn fenced(source: &str) -> String {
        format!("Before.\n\n```mermaid\n{source}\n```\n\nAfter.")
    }

    #[test]
    fn an_arrow_to_its_own_box_is_taken_out() {
        let source = "flowchart TD\nA[\"Try\"] -->|again| A\nA --> B[\"Stop\"]\nclick A \"a:1\"\nclick B \"a:2\"";
        let checked = check(&fenced(source), |_| true);
        assert_eq!(checked.problems.len(), 1);
        assert!(checked.text.contains("A --> B") && !checked.text.contains("again"), "{}", checked.text);
    }

    #[test]
    fn a_checked_text_can_always_be_drawn() {
        let checked = check(&fenced(GOOD), |link| link != "src/b.rs:3");
        assert_eq!(checked.problems, [["the link `src/b.rs:3` of box `C` leads to no line of code"]]);
        assert!(!checked.text.contains("src/b.rs"));
        assert!(for_page(&checked.text).contains("```diagram\n{"));

        let broken = check(&fenced("pie\n\"a\": 1"), |_| true);
        assert_eq!(broken.text, "Before.\n\n\n\nAfter.");
        assert_eq!(broken.problems.len(), 1);
    }

    #[test]
    fn reads_chinese_diagrams() {
        for source in [
            "flowchart TD\nA[\"网页\"] -->|\"一笔账（金额）\"| B{\"金额对吗？\"}\n网 --> B\nclick A \"a:1\"\nclick B \"a:2\"\nclick 网 \"a:3\"",
            "sequenceDiagram\nparticipant 网页\nparticipant S as 浏览器存储\n网页->>S: [保存：这一笔](a:1)\nS-->>网页: 好了",
        ] {
            let checked = check(&fenced(source), |_| true);
            assert!(checked.problems.is_empty(), "{:?}", checked.problems);
        }
    }

    #[test]
    fn only_the_wrong_diagram_is_replaced() {
        let text = format!("{}\n{}", fenced(GOOD), fenced("flowchart TD\nA[a(b)]"));
        let corrections = fenced("flowchart TD\nZ[Fixed]\nclick Z \"src/z.rs:1\"");
        let corrected = correct(&text, &corrections, |_| true);
        assert!(corrected.contains("Open a file") && corrected.contains("Fixed"), "{corrected}");
        assert!(!correct(&text, "Sorry.", |_| true).contains("a(b)"));
    }

    #[test]
    fn a_drawing_of_the_agents_own_is_only_text() {
        for (written, shown) in [
            ("```diagram\n{}\n```", "```text\n{}\n```"),
            ("- ~~~~ diagram x\n  {}", "- ~~~~ text\n  {}"),
            ("A diagram: `x` é", "A diagram: `x` é"),
        ] {
            assert_eq!(for_page(written), shown);
        }
    }

    #[test]
    fn a_diagram_that_is_still_being_written_is_empty() {
        assert_eq!(for_page("One.\n```mermaid\nflowchart TD\nA["), "One.\n```diagram\n```");
        assert_eq!(for_page("```rust\nfn a() {}\n```"), "```rust\nfn a() {}\n```");
    }

    #[test]
    fn both_kinds_are_written_for_the_page() {
        let checked = check(&fenced("sequenceDiagram\nA->>A: [Wait](a:1)"), |_| true);
        assert!(checked.problems.is_empty(), "{:?}", checked.problems);
        assert!(for_page(&checked.text).contains("```diagram\n{\"parts\":[{"), "{}", checked.text);
        assert!(for_page(&fenced(GOOD)).contains("```diagram\n{\"boxes\":[{"));
    }
}

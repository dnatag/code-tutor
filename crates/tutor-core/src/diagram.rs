//! Diagrams in an answer. Agents write them in Mermaid, which they know well, and the app reads only the simple
//! flowcharts that it can draw itself. So a mistake is found here, where the agent can still correct it, and never
//! on the page.

use std::fmt::{self, Display, Formatter};

use serde::Serialize;
use ts_rs::TS;

const OPENING: &str = "```mermaid";
const FENCE: &str = "```";
const MAX_BOXES: usize = 7;
const MAX_LABEL: usize = 60;
/// Words that begin another kind of statement.
const WORDS: [&str; 8] = ["class", "classDef", "click", "direction", "end", "linkStyle", "style", "subgraph"];

/// Boxes with arrows between them. The page chooses where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Diagram {
    pub boxes: Vec<DiagramBox>,
    pub arrows: Vec<Arrow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DiagramBox {
    pub id: String,
    pub label: String,
    /// A question that the code answers in one way or another.
    pub decision: bool,
    pub state: BoxState,
    /// Where its code is, such as `src/a.rs:12`.
    pub link: Option<String>,
}

/// What a change did to the part that a box stands for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum BoxState {
    #[default]
    Same,
    New,
    Changed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Arrow {
    pub from: String,
    pub to: String,
    pub label: String,
    pub dashed: bool,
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

/// The diagrams of a text for the page, which draws a `diagram` block. It is empty while the agent still writes it.
pub(crate) fn for_page(text: &str) -> String {
    replace(text, |source, complete| match Diagram::parse(source) {
        Ok(mut diagram) if complete => {
            diagram.arrows.retain(|arrow| arrow.from != arrow.to); // Not checked yet while the answer goes on.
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
            diagram.to_string()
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
    /// Reads a Mermaid flowchart. The error says what to change, in words for the agent.
    pub(crate) fn parse(source: &str) -> Result<Self, String> {
        let mut statements = source
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("%%"))
            .flat_map(statements);
        let header = statements.next().unwrap_or_default();
        if !matches!(header.split_whitespace().next(), Some("flowchart" | "graph")) {
            return Err(format!("only flowcharts can be drawn: start with `flowchart TD`, not `{header}`"));
        }
        let mut diagram = Self::default();
        for statement in statements {
            let (word, rest) = statement.split_once(char::is_whitespace).unwrap_or((statement, ""));
            match word {
                "classDef" | "style" | "linkStyle" | "direction" => {} // The app has its own look.
                "subgraph" | "end" => return Err("a subgraph can't be drawn: use only boxes and arrows".into()),
                "class" => diagram.read_class(rest)?,
                "click" => diagram.read_click(rest)?,
                _ => Reader { rest: statement, statement, diagram: &mut diagram }.read()?,
            }
        }
        if diagram.boxes.is_empty() {
            return Err("it has no boxes".into());
        }
        Ok(diagram)
    }

    fn read_class(&mut self, rest: &str) -> Result<(), String> {
        let (ids, class) = rest.trim().rsplit_once(char::is_whitespace).ok_or("`class` needs a box and a name")?;
        for id in ids.split(',').map(str::trim) {
            self.find(id).ok_or_else(|| format!("`class` names the box `{id}`, which isn't there"))?.set_state(class);
        }
        Ok(())
    }

    fn read_click(&mut self, rest: &str) -> Result<(), String> {
        let (id, target) = rest.trim().split_once(char::is_whitespace).ok_or("`click` needs a box and a link")?;
        let link = target.split('"').nth(1).ok_or_else(|| format!("the link of `{id}` needs double quotes"))?;
        let found = self.find(id).ok_or_else(|| format!("`click` names the box `{id}`, which isn't there"))?;
        found.link = Some(link.to_owned());
        Ok(())
    }

    fn find(&mut self, id: &str) -> Option<&mut DiagramBox> {
        self.boxes.iter_mut().find(|found| found.id == id)
    }

    /// Finds problems that don't stop it from being drawn, and takes out links that lead nowhere and arrows that lead to their own box.
    fn check(&mut self, has_code: impl Fn(&str) -> bool) -> Vec<String> {
        let mut problems = Vec::new();
        if self.boxes.len() > MAX_BOXES {
            problems.push(format!("it has {} boxes: keep the {MAX_BOXES} that matter most", self.boxes.len()));
        }
        for id in self.arrows.iter().filter(|arrow| arrow.from == arrow.to).map(|arrow| &arrow.from) {
            problems.push(format!("an arrow leads from box `{id}` to itself: say it in the text of the box"));
        }
        self.arrows.retain(|arrow| arrow.from != arrow.to);
        for found in &mut self.boxes {
            if found.label.chars().count() > MAX_LABEL {
                problems.push(format!("the text of box `{}` is too long: use a few words", found.id));
            }
            match &found.link {
                None => problems.push(format!("box `{}` has no `click` line with a link to its code", found.id)),
                Some(link) if !has_code(link) => {
                    problems.push(format!("the link `{link}` of box `{}` leads to no line of code", found.id));
                    found.link = None;
                }
                Some(_) => {}
            }
        }
        problems
    }
}

impl DiagramBox {
    /// Any other class only changes the look, which the app decides.
    fn set_state(&mut self, class: &str) {
        self.state = match class {
            "new" | "added" => BoxState::New,
            "changed" => BoxState::Changed,
            "removed" => BoxState::Removed,
            _ => return,
        };
    }
}

/// As Mermaid, in the form that [`Diagram::parse`] and every other tool can read.
impl Display for Diagram {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let quoted = |text: &str| text.replace('"', "#quot;");
        writeln!(out, "{OPENING}\nflowchart TD")?;
        for DiagramBox { id, label, decision, state, link } in &self.boxes {
            let (open, close) = if *decision { ("{", "}") } else { ("[", "]") };
            write!(out, "  {id}{open}\"{}\"{close}", quoted(label))?;
            match state {
                BoxState::Same => writeln!(out)?,
                BoxState::New => writeln!(out, ":::new")?,
                BoxState::Changed => writeln!(out, ":::changed")?,
                BoxState::Removed => writeln!(out, ":::removed")?,
            }
            if let Some(link) = link {
                writeln!(out, "  click {id} \"{link}\"")?;
            }
        }
        for Arrow { from, to, label, dashed } in &self.arrows {
            let arrow = if *dashed { "-.->" } else { "-->" };
            let label = if label.is_empty() { String::new() } else { format!("|\"{}\"|", quoted(label)) };
            writeln!(out, "  {from} {arrow}{label} {to}")?;
        }
        write!(out, "{FENCE}")
    }
}

/// Splits a line at semicolons, but not inside quotes or brackets.
fn statements(line: &str) -> Vec<&str> {
    let (mut found, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0_usize, false);
    for (at, character) in line.char_indices() {
        match character {
            '"' => quoted = !quoted,
            '[' | '(' | '{' if !quoted => depth += 1,
            ']' | ')' | '}' if !quoted => depth = depth.saturating_sub(1),
            ';' if !quoted && depth == 0 => {
                found.push(&line[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    found.push(&line[start..]);
    found.into_iter().map(str::trim).filter(|statement| !statement.is_empty()).collect()
}

/// The ways to draw a box, longer ones first because they start with a shorter one.
const SHAPES: [(&str, &str); 10] = [
    ("([", "])"),
    ("[[", "]]"),
    ("[(", ")]"),
    ("[/", "/]"),
    ("((", "))"),
    ("{{", "}}"),
    ("[", "]"),
    ("(", ")"),
    ("{", "}"),
    (">", "]"),
];

/// Reads one statement with boxes and arrows, such as `A[One] --> B & C`.
struct Reader<'a> {
    rest: &'a str,
    statement: &'a str,
    diagram: &'a mut Diagram,
}

impl Reader<'_> {
    fn read(mut self) -> Result<(), String> {
        let mut from = self.boxes()?;
        while !self.rest.is_empty() {
            let (label, dashed) = self.arrow()?;
            let to = self.boxes()?;
            for from in &from {
                for to in &to {
                    let arrow = Arrow { from: from.clone(), to: to.clone(), label: label.clone(), dashed };
                    if !self.diagram.arrows.contains(&arrow) {
                        self.diagram.arrows.push(arrow);
                    }
                }
            }
            from = to;
        }
        Ok(())
    }

    fn problem(&self, expected: &str) -> String {
        let near: String = self.rest.chars().take(20).collect();
        let near = if near.is_empty() { "the end".to_owned() } else { format!("`{near}`") };
        format!("in `{}`, expected {expected} at {near}", self.statement)
    }

    fn skip(&mut self, text: &str) -> bool {
        let rest = self.rest.strip_prefix(text);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn take(&mut self, length: usize) -> &str {
        let (taken, rest) = self.rest.split_at(length);
        self.rest = rest;
        taken
    }

    fn trim(&mut self) {
        self.rest = self.rest.trim_start();
    }

    /// One box, or several with `&` between them.
    fn boxes(&mut self) -> Result<Vec<String>, String> {
        let mut ids = vec![self.one_box()?];
        loop {
            self.trim();
            if !self.skip("&") {
                return Ok(ids);
            }
            ids.push(self.one_box()?);
        }
    }

    fn one_box(&mut self) -> Result<String, String> {
        self.trim();
        let mut length = 0;
        for (at, character) in self.rest.char_indices() {
            // A dash may be part of a name, or begin an arrow.
            let inside = character == '-' && self.rest[at + 1..].starts_with(char::is_alphanumeric) && at > 0;
            if !(character.is_alphanumeric() || character == '_' || inside) {
                break;
            }
            length = at + character.len_utf8();
        }
        if length == 0 {
            return Err(self.problem("the name of a box"));
        }
        let id = self.take(length).to_owned();
        if WORDS.contains(&id.as_str()) {
            return Err(format!("`{id}` can't be the name of a box, because it means something else in Mermaid"));
        }
        let shape = SHAPES.iter().find(|(open, _)| self.rest.starts_with(open));
        let label = match shape {
            Some((open, close)) => {
                self.skip(open);
                Some(self.label(close)?)
            }
            None => None,
        };
        let class = if self.skip(":::") {
            let end = self.rest.find(|character: char| !character.is_alphanumeric() && character != '_');
            Some(self.take(end.unwrap_or(self.rest.len())).to_owned())
        } else {
            None
        };
        if self.diagram.find(&id).is_none() {
            let (label, state) = (id.clone(), BoxState::Same);
            self.diagram.boxes.push(DiagramBox { id: id.clone(), label, decision: false, state, link: None });
        }
        let found = self.diagram.find(&id).expect("it was added above");
        if let Some(label) = label.filter(|label| !label.is_empty()) {
            found.label = label;
            found.decision = shape.is_some_and(|(open, _)| *open == "{");
        }
        if let Some(class) = class {
            found.set_state(&class);
        }
        Ok(id)
    }

    /// The text up to `close`. In quotes it may contain anything else.
    fn label(&mut self, close: &str) -> Result<String, String> {
        self.trim();
        let label = if self.skip("\"") {
            let end = self.rest.find('"').ok_or_else(|| self.problem("a closing quote"))?;
            let label = self.take(end).to_owned();
            self.skip("\"");
            self.trim();
            label
        } else {
            let end = self.rest.find(close).ok_or_else(|| self.problem(&format!("`{close}`")))?;
            let label = self.take(end);
            if label.contains(['[', ']', '(', ')', '{', '}', '"', '|']) {
                return Err(format!("put the text `{label}` in double quotes, because it has brackets or quotes"));
            }
            label.to_owned()
        };
        if !self.skip(close) {
            return Err(self.problem(&format!("`{close}`")));
        }
        Ok(plain(&label))
    }

    /// An arrow, with its text and whether it is dashed.
    fn arrow(&mut self) -> Result<(String, bool), String> {
        self.trim();
        self.skip("<");
        let line = self.line();
        let dashed = line.contains('.');
        let mut label = String::new();
        if line.len() < 2 {
            return Err(self.problem("an arrow such as `-->`"));
        }
        if !self.skip(">") && line.len() == 2 {
            // The other way to write a text: `A -- text --> B`.
            let second = match line.as_str() {
                "==" => "==",
                "-." => ".-",
                _ => "--",
            };
            let end = self.rest.find(second).ok_or_else(|| self.problem("an arrow such as `-->`"))?;
            label = plain(self.take(end).trim().trim_matches('"'));
            self.line();
            self.skip(">");
        }
        self.trim();
        if self.skip("|") {
            label = self.label("|")?;
        }
        Ok((label, dashed))
    }

    fn line(&mut self) -> String {
        let end = self.rest.find(|character| !['-', '=', '.'].contains(&character)).unwrap_or(self.rest.len());
        self.take(end).to_owned()
    }
}

/// The text of a label without Mermaid's own codes.
fn plain(label: &str) -> String {
    let mut label = label.replace("#quot;", "\"").replace("\\n", " ").replace('`', "");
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
    fn reads_boxes_arrows_and_links() {
        let diagram = Diagram::parse(GOOD).unwrap();
        let labels: Vec<&str> = diagram.boxes.iter().map(|found| found.label.as_str()).collect();
        assert_eq!(labels, ["Open a file", "Is it new?", "Save (once)"]);
        assert!(diagram.boxes[1].decision);
        assert_eq!(diagram.boxes[2].state, BoxState::New);
        assert_eq!(diagram.boxes[1].link.as_deref(), Some("src/a.rs:2"));
        let arrows: Vec<_> = diagram.arrows.iter().map(|arrow| (&*arrow.from, &*arrow.label, &*arrow.to)).collect();
        assert_eq!(arrows, [("A", "", "B"), ("B", "yes", "C"), ("B", "no", "A")]);
    }

    #[test]
    fn reads_the_forms_that_agents_like() {
        let arrows = |line: &str| Diagram::parse(&format!("graph LR\n{line}")).unwrap().arrows;
        for line in ["A-->B", "A --> B;", "A ---> B", "A ==> B", "A --- B", "a-b --> c-d", "A([One])-->B[(Two)]"] {
            assert_eq!(arrows(line).len(), 1, "{line}");
        }
        assert_eq!(arrows("A --> B --> C & D").len(), 3);
        assert!(arrows("A -.-> B")[0].dashed);
        assert_eq!(arrows("A -. maybe .-> B")[0].label, "maybe");
        assert_eq!(arrows("A == sure ==> B")[0].label, "sure");
        assert_eq!(arrows("A -->|\"x; y\"| B")[0].label, "x; y");
    }

    #[test]
    fn says_what_is_wrong() {
        let problem = |source: &str| Diagram::parse(source).unwrap_err();
        assert!(problem("sequenceDiagram\nA->>B: hi").contains("only flowcharts"));
        assert!(problem("flowchart TD\nsubgraph one\nA\nend").contains("subgraph"));
        assert!(problem("flowchart TD\nA[call(x)] --> B").contains("double quotes"));
        assert!(problem("flowchart TD\nA[One --> B").contains("expected `]`"));
        assert!(problem("flowchart TD\nA B").contains("an arrow"));
        assert!(problem("flowchart TD\nA -->").contains("the name of a box at the end"));
        assert!(problem("flowchart TD\nclick A \"x\"").contains("isn't there"));
        assert!(problem("flowchart TD").contains("no boxes"));
    }

    #[test]
    fn what_it_writes_can_be_read_again() {
        let mut diagram = Diagram::parse(GOOD).unwrap();
        diagram.boxes[0].label = "Say \"hi\" [now]".into();
        diagram.arrows[1].label = "a|b".into();
        let written = diagram.to_string();
        let source = written.trim_start_matches(OPENING).trim_end_matches(FENCE);
        assert_eq!(Diagram::parse(source).unwrap(), diagram);
    }

    #[test]
    fn a_word_of_mermaid_is_no_name_for_a_box() {
        for source in ["click[\"Click\"] --> b", "a --> direction[\"Turn\"]"] {
            assert!(Diagram::parse(&format!("flowchart TD\n{source}")).unwrap_err().contains("name of a box"));
        }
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
    fn only_the_wrong_diagram_is_replaced() {
        let text = format!("{}\n{}", fenced(GOOD), fenced("flowchart TD\nA[a(b)]"));
        let corrections = fenced("flowchart TD\nZ[Fixed]\nclick Z \"src/z.rs:1\"");
        let corrected = correct(&text, &corrections, |_| true);
        assert!(corrected.contains("Open a file") && corrected.contains("Fixed"), "{corrected}");
        assert!(!correct(&text, "Sorry.", |_| true).contains("a(b)"));
    }

    #[test]
    fn a_diagram_that_is_still_being_written_is_empty() {
        assert_eq!(for_page("One.\n```mermaid\nflowchart TD\nA["), "One.\n```diagram\n```");
        assert_eq!(for_page("```rust\nfn a() {}\n```"), "```rust\nfn a() {}\n```");
    }
}

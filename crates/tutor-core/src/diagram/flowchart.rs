//! Boxes with arrows between them, such as the parts of a change.

use std::fmt::{self, Display, Formatter};

use serde::Serialize;
use ts_rs::TS;

use super::{MAX_LABEL, plain};

const MAX_BOXES: usize = 7;
/// Words that begin another kind of statement.
const WORDS: [&str; 8] = ["class", "classDef", "click", "direction", "end", "linkStyle", "style", "subgraph"];

/// Boxes with arrows between them. The page chooses where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Flowchart {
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

impl Flowchart {
    /// Reads a Mermaid flowchart. The error says what to change, in words for the agent.
    pub(super) fn parse(source: &str) -> Result<Self, String> {
        let mut statements = source
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("%%"))
            .flat_map(statements);
        statements.next(); // The header, which says that it is a flowchart.
        let mut chart = Self::default();
        for statement in statements {
            let (word, rest) = statement.split_once(char::is_whitespace).unwrap_or((statement, ""));
            match word {
                "classDef" | "style" | "linkStyle" | "direction" => {} // The app has its own look.
                "subgraph" | "end" => return Err("a subgraph can't be drawn: use only boxes and arrows".into()),
                "class" => chart.read_class(rest)?,
                "click" => chart.read_click(rest)?,
                _ => Reader { rest: statement, statement, chart: &mut chart }.read()?,
            }
        }
        if chart.boxes.is_empty() {
            return Err("it has no boxes".into());
        }
        Ok(chart)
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
    pub(super) fn check(&mut self, has_code: impl Fn(&str) -> bool) -> Vec<String> {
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

/// As Mermaid, in the form that [`Flowchart::parse`] and every other tool can read.
impl Display for Flowchart {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let quoted = |text: &str| text.replace('"', "#quot;");
        writeln!(out, "flowchart TD")?;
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
        Ok(())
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
    chart: &'a mut Flowchart,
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
                    if !self.chart.arrows.contains(&arrow) {
                        self.chart.arrows.push(arrow);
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
        if self.chart.find(&id).is_none() {
            let (label, state) = (id.clone(), BoxState::Same);
            self.chart.boxes.push(DiagramBox { id: id.clone(), label, decision: false, state, link: None });
        }
        let found = self.chart.find(&id).expect("it was added above");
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

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "flowchart TD\n  A[Open a file] --> B{Is it new?}\n  B -->|yes| C[\"Save (once)\"]:::new\n  \
                        B -- no --> A\n  click A \"src/a.rs:1\"\n  click B href \"src/a.rs:2\" \"Tip\"\n  \
                        click C \"src/b.rs:3\"";

    #[test]
    fn reads_boxes_arrows_and_links() {
        let diagram = Flowchart::parse(GOOD).unwrap();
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
        let arrows = |line: &str| Flowchart::parse(&format!("graph LR\n{line}")).unwrap().arrows;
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
        let problem = |source: &str| Flowchart::parse(source).unwrap_err();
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
        let mut diagram = Flowchart::parse(GOOD).unwrap();
        diagram.boxes[0].label = "Say \"hi\" [now]".into();
        diagram.arrows[1].label = "a|b".into();
        assert_eq!(Flowchart::parse(&diagram.to_string()).unwrap(), diagram);
    }

    #[test]
    fn a_word_of_mermaid_is_no_name_for_a_box() {
        for source in ["click[\"Click\"] --> b", "a --> direction[\"Turn\"]"] {
            assert!(Flowchart::parse(&format!("flowchart TD\n{source}")).unwrap_err().contains("name of a box"));
        }
    }
}

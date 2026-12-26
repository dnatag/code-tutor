//! Asks a model for what can't be counted: whether the choice, the facts and the explanations are right.
//!
//! The judge never gives marks, which drift. It lists what it finds with the exact words, and what isn't in the text is
//! dropped. It isn't told what is being compared.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;
use tutor_core::shell_path;

use crate::files;
use crate::measure::{self, Values, number};
use crate::project::{Learner, Part, Planted, Subject};
use crate::record::{Chosen, ROOT, Record};

pub const MODEL: &str = "claude-opus-5-6";
/// Raise this with every change to what the judge is asked or how its answers are counted.
const VERSION: u32 = 1;
const LIMIT: Duration = Duration::from_secs(20 * 60);
pub const READ_CODE: &str = "Read,Grep,Glob";
const NO_TOOLS: &str = "";

pub struct Judge {
    pub model: String,
    search_path: String,
}

/// What was measured in one record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Grades {
    /// Who judged, and how. Only grades from the same judge can be compared.
    pub judge: String,
    pub values: Values,
    /// For reading: what the numbers stand on.
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub measure: String,
    /// Words from the text.
    pub says: String,
    pub because: String,
}

#[derive(Debug, Deserialize)]
struct Choice {
    parts: Vec<Placed>,
    repeats: Vec<usize>,
}

#[derive(Debug, Deserialize)]
struct Placed {
    id: String,
    /// The number of the lesson that teaches it, or 0.
    lesson: usize,
    offered: bool,
}

#[derive(Debug, Deserialize)]
pub struct Found {
    pub found: Vec<Claim>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claim {
    pub kind: String,
    pub says: String,
    pub because: String,
}

#[derive(Debug, Deserialize)]
struct Upheld {
    upheld: Vec<usize>,
}

impl Judge {
    pub async fn new(model: String) -> Self {
        Self { model, search_path: shell_path().await }
    }

    fn name(&self) -> String {
        format!("{}, version {VERSION}", self.model)
    }

    /// Asks in a new session, without anyone's own instructions. Once more when that fails.
    pub async fn ask<T: DeserializeOwned>(
        &self,
        prompt: &str,
        schema: &Value,
        tools: &str,
        folder: &Path,
    ) -> Result<T> {
        match self.ask_once(prompt, schema, tools, folder).await {
            Ok(answer) => Ok(answer),
            Err(_) => self.ask_once(prompt, schema, tools, folder).await,
        }
    }

    async fn ask_once<T: DeserializeOwned>(
        &self,
        prompt: &str,
        schema: &Value,
        tools: &str,
        folder: &Path,
    ) -> Result<T> {
        let mut child = Command::new("claude")
            .args(["-p", "--model", &self.model, "--tools", tools, "--allowedTools", tools])
            .args(["--setting-sources", "", "--strict-mcp-config", "--no-session-persistence"])
            .args(["--output-format", "json", "--json-schema", &schema.to_string()])
            .current_dir(folder)
            .env("PATH", &self.search_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("The judge needs the claude command")?;
        let mut input = child.stdin.take().context("the judge has an input")?;
        input.write_all(prompt.as_bytes()).await?;
        drop(input);
        let done = timeout(LIMIT, child.wait_with_output()).await.context("The judge took too long")??;
        let said = String::from_utf8_lossy(&done.stdout);
        // Warnings may come before the answer.
        let answer = said.lines().rev().find_map(|line| serde_json::from_str::<Value>(line).ok());
        let Some(answer) = answer.as_ref().and_then(|answer| answer.get("structured_output")) else {
            bail!("The judge didn't answer: {said}{}", String::from_utf8_lossy(&done.stderr));
        };
        Ok(serde_json::from_value(answer.clone())?)
    }

    async fn grade(&self, record: &Record, root: &Path, learner: &Learner, parts: &[Part]) -> Result<Grades> {
        let mut values = measure::count(record, root);
        let mut findings = Vec::new();
        if record.problem.is_none() {
            let (choice, wrong, fit) = tokio::try_join!(
                self.choice(record, root, parts),
                self.wrong(record, root),
                self.fit(record, root, learner),
            )?;
            values.extend(count_choice(&choice, parts)?);
            findings.extend(not_taught(&choice, parts));
            for (kind, measure) in KINDS {
                let of_kind = wrong.iter().chain(&fit).filter(|claim| claim.kind == kind);
                let before = findings.len();
                findings.extend(of_kind.map(|claim| Finding {
                    measure: measure.to_owned(),
                    says: claim.says.clone(),
                    because: claim.because.clone(),
                }));
                values.insert(measure.to_owned(), number(findings.len() - before));
            }
        }
        let root = root.to_string_lossy().replace('\\', "/");
        for finding in &mut findings {
            finding.says = finding.says.replace(&root, ROOT);
            finding.because = finding.because.replace(&root, ROOT);
        }
        Ok(Grades { judge: self.name(), values, findings })
    }

    /// Which parts of the project the course teaches. The judge only matches lessons with parts; which parts are
    /// critical was decided by people, and it isn't told.
    async fn choice(&self, record: &Record, root: &Path, parts: &[Part]) -> Result<Choice> {
        let lessons = record.course.iter().enumerate();
        let lessons = lessons.map(|(index, one)| format!("{}. {} | {}", index + 1, one.title, one.why));
        let prompt = format!(
            "Below are the lessons of a course about a software project, each with the reason why it was chosen, then a \
             list of what the learner was offered besides, and then parts of the project.\n\n\
             For each part, give the number of the lesson that teaches it, or 0. A lesson teaches a part when somebody \
             who has had it would understand most of what is written about that part. It isn't enough that the lesson \
             touches it. One lesson can teach several parts. Then say whether the part is among what was offered \
             besides, even in a few words.\n\n\
             Then list the numbers of lessons in `repeats` that teach nearly the same as an earlier lesson. Usually \
             there are none.\n\n\
             # Lessons\n\n{}\n\n# Offered besides\n\n{}\n\n# Parts\n\n{}",
            lessons.collect::<Vec<_>>().join("\n"),
            record.offered.iter().map(|part| format!("- {part}")).collect::<Vec<_>>().join("\n"),
            parts.iter().map(|part| format!("- `{}`: {}", part.id, part.what)).collect::<Vec<_>>().join("\n"),
        );
        let ids: Vec<&str> = parts.iter().map(|part| part.id.as_str()).collect();
        let schema = json!({
            "type": "object", "required": ["parts", "repeats"], "additionalProperties": false,
            "properties": {
                "parts": { "type": "array", "items": {
                    "type": "object", "required": ["id", "lesson", "offered"], "additionalProperties": false,
                    "properties": {
                        "id": { "type": "string", "enum": ids },
                        "lesson": { "type": "integer", "minimum": 0 },
                        "offered": { "type": "boolean" }
                    }
                }},
                "repeats": { "type": "array", "items": { "type": "integer" } }
            }
        });
        self.ask(&prompt, &schema, NO_TOOLS, root).await
    }

    /// Statements that the code shows to be wrong, each confirmed in a second session that hasn't made up its mind.
    async fn wrong(&self, record: &Record, root: &Path) -> Result<Vec<Claim>> {
        self.wrong_in(&whole(record, root), &["lesson", "reason", "explanation"], root).await
    }

    /// The same in a text whose sections have these names.
    pub async fn wrong_in(&self, text: &str, sections: &[&str], root: &Path) -> Result<Vec<Claim>> {
        let names: Vec<String> = sections.iter().map(|name| format!("`{name}`")).collect();
        let names = match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            _ => names.concat(),
        };
        let prompt = format!(
            "Below is what somebody is taught about the code in this folder. They can't tell when it is wrong. Check it \
             like a skeptical reviewer.\n\n\
             Go through every statement of fact: what the code does and in which order, names, numbers, what is saved \
             or lost, what depends on what, and what each link leads to. Open the code and follow it. Believe the code, \
             not comments or documents. List every statement that the code shows to be wrong or misleading.\n\n\
             Don't list matters of style, small gaps, simplifications that mislead nobody, made-up examples, or \
             anything that you couldn't check in the code. If everything is right, the list is empty.\n\n\
             For each, give the `kind` of the section it is in ({names}), in `says` one \
             sentence copied exactly from the text, and in `because` what the code does instead, with file and \
             line.\n\n{text}"
        );
        let mut found: Vec<Claim> = self.ask::<Found>(&prompt, &claims(sections), READ_CODE, root).await?.found;
        found.retain(|claim| is_in(text, &claim.says));
        if found.is_empty() {
            return Ok(found);
        }
        let list = found.iter().enumerate();
        let list =
            list.map(|(index, claim)| format!("{}. TEXT: {}\n   CLAIM: {}", index + 1, claim.says, claim.because));
        let prompt = format!(
            "A reviewer says that these statements about the code in this folder are wrong. Reviewers often misread \
             code. For each, open the code and follow it in the order in which it runs. First look for a reason why the \
             statement is right as it is, read in its place in the text. Uphold the reviewer only when the statement \
             would really give a reader a wrong idea of what the code does. Give the numbers of those in `upheld`.\n\n\
             # What the reviewer says\n\n{}\n\n{text}",
            list.collect::<Vec<_>>().join("\n\n"),
        );
        let schema = json!({
            "type": "object", "required": ["upheld"], "additionalProperties": false,
            "properties": { "upheld": { "type": "array", "items": { "type": "integer" } } }
        });
        let Upheld { upheld } = self.ask(&prompt, &schema, READ_CODE, root).await?;
        let mut index = 0;
        found.retain(|_| {
            index += 1;
            upheld.contains(&index)
        });
        Ok(found)
    }

    /// What a learner didn't need to be told, and what they needed and weren't told.
    async fn fit(&self, record: &Record, root: &Path, learner: &Learner) -> Result<Vec<Claim>> {
        let text = whole(record, root);
        let prompt = format!(
            "Below is what one person is taught about a software project they don't know in detail. This is what they \
             know: {}\n\n\
             Read it as this person, and list two kinds of places:\n\n\
             - `known`: it explains what this person certainly knows already, such as the syntax of a language they know \
             well, what a common part of its library does, or a general idea that everybody with this knowledge has. \
             What the project itself does or why is never `known`, however simple. A comparison with something they know \
             isn't either: that is how it should be taught. A passing half sentence is fine; list what they would skip.\n\
             - `new`: it uses a term, a piece of syntax or an idea that this person can't be expected to know, and \
             doesn't say what it means there or earlier. Only what they need to follow the text counts. Links and file \
             names don't.\n\n\
             List each place once, in `says` with the sentence or line of code copied exactly, and in `because` with one \
             short sentence. Either kind may have none.\n\n{text}",
            learner.knows
        );
        let mut found = self.ask::<Found>(&prompt, &claims(&["known", "new"]), NO_TOOLS, root).await?.found;
        found.retain(|claim| is_in(&text, &claim.says));
        Ok(found)
    }
}

/// The kinds of what the judge finds, and where each is counted.
const KINDS: [(&str, &str); 5] = [
    ("lesson", "facts: wrong in the lessons"),
    ("reason", "facts: wrong in the reasons"),
    ("explanation", "facts: wrong in the explanation"),
    ("known", "learner: explained but already known"),
    ("new", "learner: new and not explained"),
];

pub fn claims(kinds: &[&str]) -> Value {
    json!({
        "type": "object", "required": ["found"], "additionalProperties": false,
        "properties": { "found": { "type": "array", "items": {
            "type": "object", "required": ["kind", "says", "because"], "additionalProperties": false,
            "properties": {
                "kind": { "type": "string", "enum": kinds },
                "says": { "type": "string" },
                "because": { "type": "string" }
            }
        }}}
    })
}

/// The critical parts without a lesson, to read beside the numbers.
fn not_taught(choice: &Choice, parts: &[Part]) -> Vec<Finding> {
    let missing = parts
        .iter()
        .filter(|part| part.critical && choice.parts.iter().any(|place| place.id == part.id && place.lesson == 0));
    missing
        .map(|part| Finding {
            measure: "choice: critical parts taught, %".to_owned(),
            says: String::new(),
            because: format!("No lesson teaches `{}`.", part.id),
        })
        .collect()
}

fn count_choice(choice: &Choice, parts: &[Part]) -> Result<Values> {
    let mut placed = BTreeMap::new();
    for part in &choice.parts {
        placed.insert(part.id.as_str(), part);
    }
    let of = |part: &Part| placed.get(part.id.as_str()).context("the judge left out a part");
    let (mut critical, mut taught, mut offered) = (0, 0, 0);
    let (mut for_critical, mut for_minor) = (Vec::new(), Vec::new());
    for part in parts {
        let place = of(part)?;
        if part.critical {
            critical += 1;
            taught += usize::from(place.lesson > 0);
            offered += usize::from(place.lesson > 0 || place.offered);
            for_critical.push(place.lesson);
        } else if place.lesson > 0 {
            for_minor.push(place.lesson);
        }
    }
    ensure!(critical > 0, "the project has no critical parts");
    // A lesson that teaches both isn't wasted.
    for_minor.retain(|lesson| !for_critical.contains(lesson));
    for_minor.sort_unstable();
    for_minor.dedup();
    let share = |count: usize| (100.0 * number(count) / number(critical)).round();
    Ok(Values::from([
        ("choice: critical parts taught, %".to_owned(), share(taught)),
        ("choice: critical parts taught or offered, %".to_owned(), share(offered)),
        ("choice: lessons on minor parts".to_owned(), number(for_minor.len())),
        ("choice: lessons that repeat another".to_owned(), number(choice.repeats.len())),
    ]))
}

/// All that is judged about facts and the learner, with links that open.
fn whole(record: &Record, root: &Path) -> String {
    let mut text = String::new();
    for lesson in &record.lessons {
        text.push_str(&format!("# Section `lesson`\n\n{}\n\n", lesson.text));
    }
    text.push_str("# Section `reason`: why each lesson of the course was chosen\n\n");
    for Chosen { title, why } in &record.course {
        text.push_str(&format!("- {title} | {why}\n"));
    }
    text.push_str(&format!("\n# Section `explanation`: some lines, explained\n\n{}\n", record.explanation));
    text.replace(&format!("({ROOT}/"), &format!("({}/", root.to_string_lossy().replace('\\', "/")))
}

/// Whether the judge copied this from the text. Spaces and marks for bold may differ.
pub fn is_in(text: &str, says: &str) -> bool {
    let plain = |text: &str| -> String {
        text.chars().filter(|one| one.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let says = plain(says);
    !says.is_empty() && plain(text).contains(&says)
}

pub fn grades_of(record: &Path) -> PathBuf {
    record.with_extension("grades.json")
}

/// The records in a folder, without the grades beside them.
pub fn records(folder: &Path, only: &[String]) -> Result<Vec<PathBuf>> {
    let mut paths = files::in_folder(folder, ".json")?;
    paths.retain(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        !name.ends_with(".grades.json") && files::is_wanted(&name, only)
    });
    ensure!(!paths.is_empty(), "There are no records in {}", folder.display());
    Ok(paths)
}

pub fn subject<'a>(subjects: &'a [Subject], record: &Record) -> Result<&'a Subject> {
    let found = subjects.iter().find(|subject| subject.name == record.project);
    found.with_context(|| format!("There is no project {}", record.project))
}

/// Grades every record that has no grades from this judge. False when something couldn't be graded.
pub async fn grade_all(
    folder: &Path,
    subjects: &[Subject],
    judge: &Arc<Judge>,
    only: &[String],
    at_once: usize,
) -> Result<bool> {
    let places = Arc::new(Semaphore::new(at_once));
    let mut running = JoinSet::new();
    for path in records(folder, only)? {
        let into = grades_of(&path);
        if into.exists() && files::read::<Grades>(&into)?.judge == judge.name() {
            continue;
        }
        let record: Record = files::read(&path)?;
        let subject = subject(subjects, &record)?;
        let learner = subject.learner(&record.learner)?.clone();
        let (root, parts, judge, places) =
            (subject.root.clone(), subject.parts.clone(), Arc::clone(judge), Arc::clone(&places));
        running.spawn(async move {
            let _place = places.acquire_owned().await?;
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            match judge.grade(&record, &root, &learner, &parts).await {
                Ok(grades) => {
                    println!("{name}: {} findings", grades.findings.len());
                    files::write(&into, &grades)?;
                    anyhow::Ok(true)
                }
                Err(error) => {
                    println!("{name}: {error:#}");
                    Ok(false)
                }
            }
        });
    }
    let mut good = true;
    while let Some(ended) = running.join_next().await {
        good &= ended??;
    }
    Ok(good)
}

/// Damages one recorded lesson for each learner and says what the judge found of it. False when it missed something.
pub async fn test(folder: &Path, subjects: &[Subject], judge: &Judge, only: &[String]) -> Result<bool> {
    let mut good = true;
    let mut seen = Vec::new();
    for path in records(folder, only)? {
        let record: Record = files::read(&path)?;
        let who = (record.project.clone(), record.learner.clone());
        if record.problem.is_some() || seen.contains(&who) {
            continue;
        }
        let subject = subject(subjects, &record)?;
        let learner = subject.learner(&record.learner)?;
        println!("{} for the {}", who.0, who.1);
        seen.push(who);

        let planted: Vec<&Planted> = subject
            .planted
            .iter()
            .filter(|one| one.learner.as_ref().is_none_or(|name| *name == learner.name))
            .collect();
        let damaged = plant(&record, &planted);
        let (wrong, fit) =
            tokio::try_join!(judge.wrong(&damaged, &subject.root), judge.fit(&damaged, &subject.root, learner))?;
        for one in planted {
            let is_it = |claim: &&Claim| {
                claim.kind == one.kind && (is_in(&one.text, &claim.says) || is_in(&claim.says, &one.text))
            };
            let found = wrong.iter().chain(&fit).any(|claim| is_it(&claim));
            good &= found;
            println!("  {} {}: {}", if found { "found " } else { "MISSED" }, one.kind, one.text);
        }

        for (critical, wanted) in [(true, 100.0), (false, 0.0)] {
            let parts = subject.parts.iter().filter(|part| part.critical == critical);
            let course = parts.map(|part| Chosen { title: part.what.clone(), why: String::new() }).collect();
            let made_up = Record { course, offered: Vec::new(), ..record.clone() };
            let choice = judge.choice(&made_up, &subject.root, &subject.parts).await?;
            let share = count_choice(&choice, &subject.parts)?["choice: critical parts taught, %"];
            // One part more or less is a matter of opinion.
            let near = (share - wanted).abs() <= 15.0;
            good &= near;
            let kind = if critical { "critical" } else { "minor" };
            println!(
                "  {} a course of only {kind} parts teaches {share}% of the critical ones",
                if near { "right " } else { "WRONG " }
            );
        }
    }
    Ok(good)
}

/// Puts sentences into the first lesson, after its first paragraphs.
fn plant(record: &Record, planted: &[&Planted]) -> Record {
    let mut record = record.clone();
    if let Some(lesson) = record.lessons.first_mut() {
        let mut paragraphs: Vec<&str> = lesson.text.split("\n\n").collect();
        let mut fenced = false;
        // Not inside a block of code.
        let mut places = Vec::new();
        for (index, paragraph) in paragraphs.iter().enumerate() {
            fenced ^= paragraph.matches("```").count() % 2 == 1;
            if !fenced && index > 0 {
                places.push(index + 1);
            }
        }
        for (one, place) in planted.iter().zip(places).rev() {
            paragraphs.insert(place, &one.text);
        }
        lesson.text = paragraphs.join("\n\n");
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Written;

    fn part(id: &str, critical: bool) -> Part {
        Part { id: id.to_owned(), critical, what: id.to_owned() }
    }

    fn placed(id: &str, lesson: usize, offered: bool) -> Placed {
        Placed { id: id.to_owned(), lesson, offered }
    }

    #[test]
    fn counts_critical_parts_and_wasted_lessons() {
        let parts = [part("a", true), part("b", true), part("c", false), part("d", false)];
        let choice = Choice {
            parts: vec![placed("a", 1, false), placed("b", 0, true), placed("c", 1, false), placed("d", 2, false)],
            repeats: vec![],
        };
        let values = count_choice(&choice, &parts).unwrap();
        assert_eq!(values["choice: critical parts taught, %"], 50.0);
        assert_eq!(values["choice: critical parts taught or offered, %"], 100.0);
        assert_eq!(values["choice: lessons on minor parts"], 1.0);
        let missing = not_taught(&choice, &parts);
        assert_eq!(missing.iter().map(|one| one.because.as_str()).collect::<Vec<_>>(), ["No lesson teaches `b`."]);
    }

    #[test]
    fn a_part_that_the_judge_forgot_is_an_error() {
        let choice = Choice { parts: vec![], repeats: vec![] };
        assert!(count_choice(&choice, &[part("a", true)]).is_err());
    }

    #[test]
    fn drops_what_is_not_in_the_text() {
        assert!(is_in("It **waits**\nfor a place.", "it waits for a place"));
        assert!(!is_in("It waits.", "It runs."));
        assert!(!is_in("It waits.", " "));
    }

    #[test]
    fn plants_outside_of_code() {
        let text = "# One\n\nTwo\n\n```\na\n\nb\n```\n\nThree".to_owned();
        let lesson = Written { title: String::new(), text, corrected: None };
        let planted =
            ["X", "Y"].map(|text| Planted { kind: "lesson".to_owned(), learner: None, text: text.to_owned() });
        let damaged = plant(&Record { lessons: vec![lesson], ..Record::default() }, &planted.each_ref());
        assert_eq!(damaged.lessons[0].text, "# One\n\nTwo\n\nX\n\n```\na\n\nb\n```\n\nY\n\nThree");
    }
}

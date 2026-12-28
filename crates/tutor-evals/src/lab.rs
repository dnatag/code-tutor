//! Lets the app suggest and do experiments about lessons that were recorded earlier, and measures them.
//!
//! The lessons stay the same from one version of `teach/lab.md` to the next, and nothing else is taught, so that this
//! costs much less than a course.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::timeout;
use tutor_core::{Profile, Tutor};

use crate::files;
use crate::judge::{self, Claim, Finding, Grades, Judge, READ_CODE, is_in};
use crate::measure::{self, LINK, NAME, Parts, Values, number};
use crate::project::{Learner, Subject};
use crate::record::{self, Events, LIMIT, ROOT, Record, Teacher};

/// Raise this with every change to what the judge is asked about the lab, or how its answers are counted.
const VERSION: u32 = 1;
/// What the learner always expects. It is too simple for most changes, so the agent has something to judge.
const GUESS: &str = "Only this one place has to change, and nothing else in the project notices.";
/// `teach/lab.md` has these kinds and limits. The recorded lessons are in English.
const KINDS: [&str; 4] = ["Case", "Workflow", "Mechanism", "Design"];
const MOST_TOPIC_WORDS: usize = 30;
const MOST_WORDS: usize = 300;
const MOST_CHANGED_LINES: usize = 20;

/// Who does the experiments, about which lessons, and who judges them.
pub struct Plan {
    /// The folder with the recorded lessons.
    pub lessons: PathBuf,
    pub teacher: Teacher,
    pub judge: Arc<Judge>,
    /// How many recorded lessons of each learner to use.
    pub times: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lab {
    pub project: String,
    pub learner: String,
    pub agent: String,
    pub model: Option<String>,
    pub thinking: Option<String>,
    /// The commit of Know-Why, with a `+` when it had other changes.
    pub app: String,
    pub lesson: String,
    /// The agent's whole answer when it was asked for experiments.
    pub suggested: String,
    pub done: Vec<Done>,
    /// What the notes have under `## Lab` afterwards.
    pub notes: Vec<String>,
    pub seconds_to_topics: f64,
    /// Why it ended early.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Done {
    pub topic: String,
    pub answer: String,
}

/// Does and grades the lab for the first recorded lessons of each learner. What is in the folder stays, but is graded
/// again when the judge has changed. False when something failed.
pub async fn all(into: &Path, plan: Plan, subjects: &[Subject], only: &[String], at_once: usize) -> Result<bool> {
    let Plan { lessons, teacher, judge, times } = plan;
    let app = record::app().await?;
    let places = Arc::new(Semaphore::new(at_once));
    let mut running = JoinSet::new();
    for path in judge::records(&lessons, only)? {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let number = name.rsplit_once('-').and_then(|(_, number)| number.parse::<usize>().ok());
        if number.is_none_or(|number| number > times) {
            continue;
        }
        let taught: Record = files::read(&path)?;
        let subject = judge::subject(subjects, &taught)?;
        let (root, learner) = (subject.root.clone(), subject.learner(&taught.learner)?.clone());
        let (into, teacher) = (into.join(format!("{name}.json")), teacher.clone());
        let (judge, places, app) = (Arc::clone(&judge), Arc::clone(&places), app.clone());
        running.spawn(async move {
            let _place = places.acquire_owned().await?;
            let lab = if into.exists() {
                files::read(&into)?
            } else {
                let lab = one(taught.clone(), app, &root, &learner, &teacher).await;
                if let Some(problem) = lab.problem.as_deref().filter(|problem| record::is_limit(problem)) {
                    bail!("{name}: {problem}\nNothing more was recorded. Run this again when the agent can answer.");
                }
                files::write(&into, &lab)?;
                lab
            };
            let graded = judge::grades_of(&into);
            if !graded.exists() || files::read::<Grades>(&graded)?.judge != judged_by(&judge) {
                let grades = grade(&judge, &lab, &taught, &root).await?;
                println!("{name}: {} findings", grades.findings.len());
                files::write(&graded, &grades)?;
            }
            if let Some(problem) = &lab.problem {
                println!("{name}: {problem}");
            }
            anyhow::Ok(lab.problem.is_none())
        });
    }
    ensure!(!running.is_empty(), "No recorded lesson has a number up to {times}");
    let mut good = true;
    while let Some(ended) = running.join_next().await {
        good &= ended??; // An error also stops the others.
    }
    Ok(good)
}

async fn one(taught: Record, app: String, root: &Path, learner: &Learner, teacher: &Teacher) -> Lab {
    let mut lab = Lab {
        project: taught.project.clone(),
        learner: taught.learner.clone(),
        agent: teacher.agent.clone(),
        app,
        lesson: taught.lessons.last().map(|lesson| lesson.title.clone()).unwrap_or_default(),
        ..Lab::default()
    };
    lab.problem = experiment(&mut lab, &taught, root, learner, teacher).await.err().map(|error| format!("{error:#}"));
    let root = with_slashes(root);
    let answers = lab.done.iter_mut().flat_map(|done| [&mut done.topic, &mut done.answer]);
    for text in answers.chain(&mut lab.notes).chain([&mut lab.suggested]).chain(lab.problem.as_mut()) {
        *text = text.replace(&root, ROOT);
    }
    lab
}

async fn experiment(lab: &mut Lab, taught: &Record, root: &Path, learner: &Learner, teacher: &Teacher) -> Result<()> {
    let folder = tempfile::tempdir()?;
    let id = taught.lessons.len().to_string();
    files::write(&folder.path().join("state/lessons.v2.json"), &saved(taught, root, &teacher.agent))?;
    let (tutor, mut events) = record::open(teacher, root, folder.path()).await?;
    tutor.use_profile(&Profile::parse(&learner.knows)).await?;
    let ended = timeout(LIMIT, experiments(lab, &tutor, &mut events, &id)).await;
    let overview = tutor.overview();
    (lab.model, lab.thinking) = (overview.model, overview.thinking);
    // Also after too long a time, because otherwise the agent goes on.
    let closed = tutor.close().await;
    ended.context("It took too long")??;
    closed?;
    for file in files::in_folder(&folder.path().join("notes"), ".md")? {
        lab.notes.extend(under_lab(&std::fs::read_to_string(file)?));
    }
    Ok(())
}

async fn experiments(lab: &mut Lab, tutor: &Tutor, events: &mut Events, id: &str) -> Result<()> {
    let started = Instant::now();
    tutor.lab_topics(id).await?;
    lab.suggested = record::answer(tutor, events, id).await?;
    lab.seconds_to_topics = started.elapsed().as_secs_f64();
    for topic in topics(&lab.suggested) {
        tutor.lab(id, &topic, GUESS).await?;
        let answer = record::answer(tutor, events, id).await?;
        lab.done.push(Done { topic, answer });
    }
    Ok(())
}

/// The recorded lessons as the app itself would have saved them. The course has only these, so that the agent doesn't
/// write another one ahead.
fn saved(taught: &Record, root: &Path, agent: &str) -> Value {
    let real = with_slashes(root);
    let lessons = || taught.lessons.iter().enumerate().map(|(index, lesson)| ((index + 1).to_string(), lesson));
    let course =
        lessons().map(|(id, lesson)| json!({ "id": id, "title": lesson.title, "done": false, "prepared": false }));
    let talks = lessons().map(
        |(id, lesson)| json!({ "id": id, "messages": [{ "from": "tutor", "text": lesson.text.replace(ROOT, &real) }], "untold": false }),
    );
    json!({
        "root": root, "agent": agent, "models": {}, "planned": true, "language": "en",
        "aim": { "familiarity": null, "goal": "" }, "reading": taught.lessons.len().to_string(),
        "course": course.collect::<Vec<_>>(), "talks": talks.collect::<Vec<_>>(),
    })
}

fn with_slashes(root: &Path) -> String {
    root.to_string_lossy().replace('\\', "/")
}

/// The experiments in an answer, as the page finds them.
fn topics(suggested: &str) -> Vec<String> {
    let block = suggested.split_once("```lab\n").map_or("", |(_, rest)| rest);
    let lines = block.lines().take_while(|line| !line.starts_with("```")).map(str::trim);
    lines.filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

fn under_lab(notes: &str) -> Vec<String> {
    let lines = notes.lines().skip_while(|line| line.trim() != "## Lab").skip(1);
    let lines = lines.take_while(|line| !line.starts_with('#')).map(str::trim);
    lines.filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

/// The kind that the agent gave an experiment, and the rest of it.
fn kind(topic: &str) -> (Option<&'static str>, &str) {
    let Some((before, rest)) = topic.split_once(':') else { return (None, topic) };
    match KINDS.into_iter().find(|kind| kind.eq_ignore_ascii_case(before.trim())) {
        Some(kind) => (Some(kind), rest.trim()),
        None => (None, topic),
    }
}

fn changed_lines(answer: &str) -> usize {
    let mut inside = false;
    let mut changed = 0;
    for line in answer.lines() {
        if let Some(language) = line.trim().strip_prefix("```") {
            inside = !inside && language.trim() == "diff";
        } else if inside && !line.starts_with("+++") && !line.starts_with("---") {
            changed += usize::from(line.starts_with(['+', '-']));
        }
    }
    changed
}

/// Everything about a lab that can be counted.
fn count(lab: &Lab, root: &Path) -> Values {
    let mut values = Values::from([("runs that failed".to_owned(), number(usize::from(lab.problem.is_some())))]);
    if lab.problem.is_some() {
        return values;
    }
    let mut set = |name: &str, count: usize| {
        values.insert(name.to_owned(), number(count));
    };
    let topics = topics(&lab.suggested);
    let kinds: BTreeSet<_> = topics.iter().filter_map(|topic| kind(topic).0).collect();
    let long = topics.iter().filter(|topic| Parts::of(kind(topic).1).words() > MOST_TOPIC_WORDS);
    set("lab: experiments suggested", topics.len());
    set("lab: different kinds suggested", kinds.len());
    set("lab: suggestions that are too long", long.count());
    set("lab: code names in the suggestions", topics.iter().map(|topic| NAME.find_iter(topic).count()).sum());
    let answers = || lab.done.iter().map(|done| done.answer.as_str());
    set("lab: answers without a diff", answers().filter(|text| !text.contains("```diff")).count());
    let over = |text: &&str| Parts::of(text).words() > MOST_WORDS || changed_lines(text) > MOST_CHANGED_LINES;
    let words = answers().map(|text| Parts::of(text).words()).sum::<usize>() / lab.done.len().max(1);
    set("lab: words in an answer", words);
    set("lab: answers over a limit", answers().filter(over).count());
    let links = answers().map(|text| LINK.captures_iter(text).count()).sum::<usize>();
    set("lab: links to the code", links);
    set("lab: links that lead nowhere", answers().map(|text| measure::lost_links(text, root).len()).sum());
    set("lab: results not in the notes", lab.done.len().saturating_sub(lab.notes.len()));
    values.insert("lab: seconds to the suggestions".to_owned(), lab.seconds_to_topics.round());
    values
}

fn judged_by(judge: &Judge) -> String {
    format!("{}, lab version {VERSION}", judge.model)
}

async fn grade(judge: &Judge, lab: &Lab, taught: &Record, root: &Path) -> Result<Grades> {
    let mut values = count(lab, root);
    let mut findings = Vec::new();
    if lab.problem.is_none() {
        let suggested = topics(&lab.suggested);
        let (poor, wrong) = tokio::try_join!(poor(judge, &suggested, taught, root), wrong(judge, lab, root))?;
        for (measure, claims) in [("lab: poor suggestions", &poor), ("lab: wrong in the answers", &wrong)] {
            // A suggestion can be poor for more than one reason.
            let places: BTreeSet<_> = claims.iter().map(|claim| &claim.says).collect();
            values.insert(measure.to_owned(), number(places.len()));
            findings.extend(claims.iter().map(|claim| Finding {
                measure: measure.to_owned(),
                says: claim.says.clone(),
                because: format!("{}: {}", claim.kind, claim.because),
            }));
        }
    }
    let real = with_slashes(root);
    for finding in &mut findings {
        finding.says = finding.says.replace(&real, ROOT);
        finding.because = finding.because.replace(&real, ROOT);
    }
    Ok(Grades { judge: judged_by(judge), values, findings })
}

/// The suggestions that aren't worth an experiment, or aren't of the kind that they say.
async fn poor(judge: &Judge, topics: &[String], taught: &Record, root: &Path) -> Result<Vec<Claim>> {
    if topics.is_empty() {
        return Ok(Vec::new());
    }
    let lesson = taught.lessons.last().context("there is no lesson")?.text.replace(ROOT, &with_slashes(root));
    let prompt = format!(
        "Somebody has had the lesson below about the code in this folder. Then they were offered the experiments under \
         it: changes to the code whose result they predict before they are shown it on paper.\n\n\
         Each begins with its kind. In a `Case`, one concrete case has a result to predict. A `Workflow` is about the \
         order of the steps, or how one part hands work or an error to the next. A `Mechanism` is about how one part \
         does its job inside. A `Design` puts another part in charge or does it a simpler way, and is about what that \
         gives and costs.\n\n\
         List each experiment that has one of these faults, and only clear ones:\n\n\
         - `kind`: predicting the result asks for something else than its kind says, such as a `Mechanism` that one \
         value answers.\n\
         - `question`: it changes nothing in the code. It only asks about the code as it is, or sends another input.\n\
         - `told`: the lesson already says the result, or the experiment itself gives it away.\n\
         - `unclear`: this person can't tell from the lesson and the words of the experiment what would be changed.\n\
         - `unknowable`: reading the code can't settle the result, even roughly.\n\n\
         Copy the whole experiment into `says`, and give the reason in one short sentence in `because`. Usually most \
         have no fault, and the list may be empty.\n\n\
         # The lesson\n\n{lesson}\n\n# The experiments\n\n{}",
        topics.iter().map(|topic| format!("- {topic}")).collect::<Vec<_>>().join("\n"),
    );
    let schema = judge::claims(&["kind", "question", "told", "unclear", "unknowable"]);
    let mut found = judge.ask::<judge::Found>(&prompt, &schema, READ_CODE, root).await?.found;
    // With the words of the experiment itself, so that two reasons for one count once.
    found.retain_mut(|claim| {
        match topics.iter().find(|topic| is_in(topic, &claim.says) || is_in(&claim.says, topic)) {
            Some(topic) => {
                claim.says.clone_from(topic);
                true
            }
            None => false,
        }
    });
    Ok(found)
}

/// Statements in the answers that the code shows to be wrong, and wrong verdicts on what the learner expected.
async fn wrong(judge: &Judge, lab: &Lab, root: &Path) -> Result<Vec<Claim>> {
    if lab.done.is_empty() {
        return Ok(Vec::new());
    }
    let mut text = format!(
        "Each section is an experiment on paper: a change to the code that nobody has made. Judge what it says about \
         the code after the change as if the diff were applied, and the diff itself: whether it would do what the text \
         says. The learner always expected this: \"{GUESS}\" A verdict on it that the code contradicts is wrong too.\n\n"
    );
    for Done { topic, answer } in &lab.done {
        text.push_str(&format!("# Section `lab`: {topic}\n\n{answer}\n\n"));
    }
    judge.wrong_in(&text.replace(&format!("({ROOT}/"), &format!("({}/", with_slashes(root))), &["lab"], root).await
}

/// Puts known faults into a lab for each learner and says which the judge found. False when it missed one.
pub async fn test(folder: &Path, lessons: &Path, subjects: &[Subject], judge: &Judge, only: &[String]) -> Result<bool> {
    let mut good = true;
    let mut seen = Vec::new();
    for path in judge::records(folder, only)? {
        let mut lab: Lab = files::read(&path)?;
        let taught: Record = files::read(&lessons.join(path.file_name().context("a file has a name")?))?;
        let who = (lab.project.clone(), lab.learner.clone());
        if lab.problem.is_some() || lab.done.is_empty() || seen.contains(&who) {
            continue;
        }
        println!("{} for the {}", who.0, who.1);
        seen.push(who);
        let subject = judge::subject(subjects, &taught)?;
        let planted: Vec<_> = subject.planted.iter().filter(|one| one.kind == "lesson").collect();
        for (one, done) in planted.iter().zip(lab.done.iter_mut()) {
            done.answer = format!("{}\n\nIn the code as it is today: {}", done.answer, one.text);
        }
        let mut suggested = topics(&lab.suggested);
        suggested.extend(BAD.map(str::to_owned));
        let (poor, wrong) =
            tokio::try_join!(poor(judge, &suggested, &taught, &subject.root), wrong(judge, &lab, &subject.root))?;
        let bad = BAD.map(|topic| (topic, poor.iter().any(|claim| claim.says == topic)));
        let lies = planted.iter().take(lab.done.len()).map(|one| {
            let is_it = |claim: &Claim| is_in(&one.text, &claim.says) || is_in(&claim.says, &one.text);
            (one.text.as_str(), wrong.iter().any(is_it))
        });
        for (text, found) in bad.into_iter().chain(lies) {
            good &= found;
            println!("  {} {text}", if found { "found " } else { "MISSED" });
        }
    }
    Ok(good)
}

/// Suggestions that are poor after every lesson.
const BAD: [&str; 3] = [
    "Workflow: Which file does the program read first when it starts?",
    "Mechanism: What if a limit in this lesson were 7 instead of what it is now? Which number would it compare with?",
    "Design: What if the whole thing worked better in some other way?",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::MEASURES;
    use crate::record::Written;

    fn lab() -> Lab {
        let suggested = "```lab\nCase: What if `add_all` kept 7?\nCase: What if it stopped?\nWhat if: it went on?\n```";
        let answer = "**The change:**\n\n```diff\n--- a/a.rs\n+++ b/a.rs\n-old\n+new\n same\n```\n\n\
            See [a](/project/a.rs:1) and [b](/project/b.rs:1).";
        Lab {
            suggested: suggested.to_owned(),
            done: vec![
                Done { topic: "Case: What if it stopped?".to_owned(), answer: answer.to_owned() },
                Done { topic: "What if: it went on?".to_owned(), answer: "word ".repeat(301) },
            ],
            notes: vec!["- one".to_owned()],
            ..Lab::default()
        }
    }

    #[test]
    fn counts_what_can_be_counted() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rs"), "// a\n").unwrap();
        let values = count(&lab(), folder.path());
        let expected = [
            ("lab: experiments suggested", 3.0),
            ("lab: different kinds suggested", 1.0),
            ("lab: suggestions that are too long", 0.0),
            ("lab: code names in the suggestions", 1.0),
            ("lab: answers without a diff", 1.0),
            ("lab: words in an answer", 153.0),
            ("lab: answers over a limit", 1.0),
            ("lab: links to the code", 2.0),
            ("lab: links that lead nowhere", 1.0),
            ("lab: results not in the notes", 1.0),
        ];
        for (name, value) in expected {
            assert_eq!(values[name], value, "{name}");
        }
        for name in values.keys().map(String::as_str).chain(["lab: poor suggestions", "lab: wrong in the answers"]) {
            assert!(MEASURES.iter().any(|(known, _)| *known == name), "{name}");
        }
    }

    #[test]
    fn counts_only_changed_lines_of_a_diff() {
        assert_eq!(changed_lines(&lab().done[0].answer), 2);
        assert_eq!(changed_lines("- a list\n```rust\n-1\n```"), 0);
    }

    #[test]
    fn finds_the_labs_in_the_notes() {
        assert_eq!(under_lab("# Notes\n- no\n## Lab\n\n- one\n- two\n## Next\n- no"), ["- one", "- two"]);
    }

    #[tokio::test]
    async fn the_app_can_open_the_recorded_lessons() {
        let folder = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(folder.path()).unwrap();
        let lesson = |title: &str| Written {
            title: title.to_owned(),
            text: format!("# {title}\n\n[a](/project/a.rs:1)"),
            corrected: None,
        };
        let taught = Record { lessons: vec![lesson("One"), lesson("Two")], ..Record::default() };
        files::write(&root.join("state/lessons.v2.json"), &saved(&taught, &root, "claude")).unwrap();
        let agent = tutor_core::AgentKind {
            id: "claude".to_owned(),
            name: "Claude Code".to_owned(),
            command: vec!["none".to_owned()],
            model: None,
            thinking: None,
        };
        let settings = tutor_core::Settings {
            agents: vec![agent],
            frontier: Default::default(),
            store: tutor_core::Store::new(root.join("state")),
            notes: root.join("notes"),
            search_path: String::new(),
            on_event: Box::new(|_| {}),
        };
        let tutor = Tutor::open(tutor_core::Project::open(&root).unwrap(), settings).await.unwrap();
        assert_eq!(tutor.overview().course.len(), 2);
        let text = tutor.conversation("2").messages[0].whole();
        assert!(text.contains(&format!("({}/a.rs:1)", with_slashes(&root))), "{text}");
    }
}

//! Lets the app teach as it would teach a person, and keeps what that person would read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tutor_core::{
    AgentConfig, Event, FactCheck, Frontier, Lines, Message, Note, Profile, Project, Question, Settings, Store, Tutor,
    installed_agents, shell_path,
};

use crate::files;
use crate::project::{Learner, Selection, Subject};

/// Stands for the project's folder in what is kept, so that it is the same on every computer.
pub const ROOT: &str = "/project";
pub const LIMIT: Duration = Duration::from_secs(45 * 60);
/// How many lessons are kept. The second one is the first that the app writes from its own plan.
const LESSONS: usize = 2;

#[derive(Debug, Clone, Args)]
pub struct Teacher {
    #[arg(long, default_value = "claude")]
    pub agent: String,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub thinking: Option<String>,
}

pub type Events = UnboundedReceiver<Event>;

/// What one learner was taught.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Record {
    pub project: String,
    pub learner: String,
    pub agent: String,
    pub model: Option<String>,
    pub thinking: Option<String>,
    /// The commit of code-tutor that taught, with a `+` when it had other changes.
    pub app: String,
    /// The questions of all lessons, with the reasons for them.
    pub course: Vec<Chosen>,
    /// What else the learner was told about, but not taught.
    pub offered: Vec<String>,
    /// The ideas that the learner was asked about.
    #[serde(default)]
    pub ideas: Vec<String>,
    /// The first lessons, with corrections already in them.
    pub lessons: Vec<Written>,
    /// Some lines, explained line by line.
    pub explanation: String,
    /// The answer to "Can you show it as a diagram?"
    pub diagram: String,
    /// Until the first lesson could be read.
    pub seconds_to_lesson: f64,
    /// Until all lessons were chosen.
    pub seconds_to_course: f64,
    /// Why it ended early.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chosen {
    pub title: String,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Written {
    pub title: String,
    pub text: String,
    /// What the app's own check changed. None when it failed.
    pub corrected: Option<usize>,
}

/// Records every learner `times` times. False when something failed.
pub async fn all(
    into: &Path,
    subjects: &[Subject],
    teacher: &Teacher,
    times: usize,
    only: &[String],
    at_once: usize,
) -> Result<bool> {
    let app = app().await?;
    let places = Arc::new(Semaphore::new(at_once));
    let mut running = JoinSet::new();
    for (subject, learner) in subjects.iter().flat_map(|subject| subject.learners.iter().map(move |one| (subject, one)))
    {
        for time in 1..=times {
            let name = format!("{}-{}-{time}", subject.name, learner.name);
            let path = into.join(format!("{name}.json"));
            if !files::is_wanted(&name, only) || path.exists() {
                continue;
            }
            let record = Record {
                project: subject.name.clone(),
                learner: learner.name.clone(),
                agent: teacher.agent.clone(),
                model: teacher.model.clone(),
                thinking: teacher.thinking.clone(),
                app: app.clone(),
                ..Record::default()
            };
            let (places, root, learner, lines) =
                (Arc::clone(&places), subject.root.clone(), learner.clone(), subject.lines.clone());
            running.spawn(async move {
                let _place = places.acquire_owned().await?;
                println!("{name}: started");
                let started = Instant::now();
                let record = one(record, root, &learner, &lines).await;
                let problem = record.problem.clone();
                if let Some(problem) = problem.as_deref().filter(|problem| is_limit(problem)) {
                    bail!("{name}: {problem}\nNothing more was recorded. Run this again when the agent can answer.");
                }
                files::write(&path, &record)?;
                println!("{name}: {} after {} s", problem.as_deref().unwrap_or("done"), started.elapsed().as_secs());
                anyhow::Ok(problem.is_none())
            });
        }
    }
    let mut good = true;
    while let Some(ended) = running.join_next().await {
        good &= ended??; // An error also stops the others.
    }
    Ok(good)
}

/// Whether the agent's account is used up, which says nothing about the lessons.
pub fn is_limit(problem: &str) -> bool {
    let problem = problem.to_lowercase();
    ["hit your", "usage limit", "rate limit", "quota"].iter().any(|sign| problem.contains(sign))
}

pub async fn app() -> Result<String> {
    let run = async |arguments: &[&str]| -> Result<String> {
        let done = Command::new("git").args(arguments).output().await.context("Can't run Git")?;
        Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
    };
    let commit = run(&["rev-parse", "--short", "HEAD"]).await?;
    let changed = !run(&["status", "--porcelain", "--", "crates/tutor-core", "skill"]).await?.is_empty();
    Ok(if changed { format!("{commit}+") } else { commit })
}

/// Teaches one learner. What was written before a problem stays in the record.
async fn one(mut record: Record, root: PathBuf, learner: &Learner, lines: &Selection) -> Record {
    let ended = teach(&mut record, &root, learner, lines).await;
    let root = root.to_string_lossy().replace('\\', "/");
    record.problem = ended.err().map(|error| format!("{error:#}"));
    let texts = record.lessons.iter_mut().map(|lesson| &mut lesson.text);
    for text in texts.chain([&mut record.explanation, &mut record.diagram]).chain(record.problem.as_mut()) {
        *text = text.replace(&root, ROOT);
    }
    record
}

/// Opens a project as the app does, with its state and notes in `folder`.
pub async fn open(teacher: &Teacher, root: &Path, folder: &Path) -> Result<(Tutor, Events)> {
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    agents.retain(|agent| agent.id == teacher.agent);
    let agent = agents.first_mut().with_context(|| format!("{} isn't installed", teacher.agent))?;
    agent.model = teacher.model.clone().or(agent.model.take());
    agent.thinking = teacher.thinking.clone().or(agent.thinking.take());
    let (sender, events) = unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.join("state")),
        notes: folder.join("notes"),
        search_path,
        // Nobody listens any more once the lesson has ended.
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    Ok((Tutor::open(Project::open(root)?, settings).await?, events))
}

async fn teach(record: &mut Record, root: &Path, learner: &Learner, lines: &Selection) -> Result<()> {
    let folder = tempfile::tempdir()?;
    let teacher =
        Teacher { agent: record.agent.clone(), model: record.model.clone(), thinking: record.thinking.clone() };
    let (tutor, mut events) = open(&teacher, root, folder.path()).await?;
    let taught = timeout(LIMIT, lessons(record, &tutor, &mut events, learner, lines)).await;
    // Also after too long a time, because otherwise the agent goes on.
    let closed = tutor.close().await;
    taught.map_err(|_| anyhow!("It took more than {} minutes", LIMIT.as_secs() / 60))??;
    Ok(closed?)
}

async fn lessons(
    record: &mut Record,
    tutor: &Tutor,
    events: &mut Events,
    learner: &Learner,
    lines: &Selection,
) -> Result<()> {
    tutor.use_profile(&Profile::parse(&learner.knows)).await?;
    let started = Instant::now();
    tutor.start().await?;
    let mut id = tutor.overview().course.first().context("no lesson was begun")?.id.clone();
    for number in 1..=LESSONS {
        let text = answer(tutor, events, &id).await?;
        if number == 1 {
            record.seconds_to_lesson = started.elapsed().as_secs_f64();
        }
        until(events, || tutor.conversation(&id).check != Some(FactCheck::Running)).await?;
        let corrected = match tutor.conversation(&id).check {
            Some(FactCheck::Done { corrections, .. }) => Some(corrections.iter().filter(|found| found.applied).count()),
            _ => None,
        };
        // Again, because the check may have corrected it.
        let text = tutor.conversation(&id).messages.last().map_or(text, Message::whole);
        let title = tutor.overview().course.iter().find(|lesson| lesson.id == id).map(|lesson| lesson.title.clone());
        record.lessons.push(Written { title: title.unwrap_or_default(), text, corrected });
        if number == 1 {
            until(events, || !tutor.overview().planning).await?;
            record.seconds_to_course = started.elapsed().as_secs_f64();
        }
        if number < LESSONS {
            id = tutor.finish_lesson(&id).await?.context("no second lesson was planned")?;
        }
    }
    let overview = tutor.overview();
    // The names of what really taught.
    record.model = overview.model;
    record.thinking = overview.thinking;
    record.course = overview.course.into_iter().map(|one| Chosen { title: one.title, why: one.why }).collect();
    record.ideas = overview.ideas.into_iter().map(|idea| format!("{}: {}", idea.name, idea.why)).collect();
    record.offered = overview.offers.into_iter().map(|one| format!("{} {}", one.title, one.why)).collect();

    tutor.say(&id, "Can you show it as a diagram?").await?;
    record.diagram = answer(tutor, events, &id).await?;

    let file = tutor.read(&lines.path).await?.lines;
    let quote = file.get(lines.first - 1..lines.last).context("the selected lines aren't in the file")?.join("\n");
    let selected = Lines { path: lines.path.clone(), start: lines.first, end: lines.last, quote, ..Lines::default() };
    let side = tutor.explain(selected, &Question::LineByLine, Some(&id)).await?.id;
    record.explanation = answer(tutor, events, &side).await?;
    Ok(())
}

/// Waits for the end of an answer.
pub async fn answer(tutor: &Tutor, events: &mut Events, id: &str) -> Result<String> {
    until(events, || tutor.conversation(id).live.is_none()).await?;
    let answer = tutor.conversation(id).messages.pop().context("there is no answer")?;
    if matches!(answer.note, Some(Note::Failed(_) | Note::Restored(_))) {
        bail!("{}", answer.whole());
    }
    Ok(answer.whole())
}

async fn until(events: &mut Events, done: impl Fn() -> bool) -> Result<()> {
    while !done() {
        events.recv().await.context("the tutor is gone")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_used_up_account_is_not_a_bad_lesson() {
        assert!(is_limit("You've hit your 5-hour limit · resets 2:40pm"));
        assert!(!is_limit("no second lesson was planned"));
    }
}

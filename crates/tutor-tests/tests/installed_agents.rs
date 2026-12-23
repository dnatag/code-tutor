//! Starts the agents that are installed on this computer, without asking them anything.
//! Run with `cargo test -p tutor-tests --test installed_agents -- --ignored --nocapture`.

use std::path::Path;

use tutor_core::{AgentConfig, Changes, FoundChange, Project, Settings, Store, Tutor, installed_agents, shell_path};

#[tokio::test]
#[ignore = "needs real agents, and may download their adapters"]
async fn every_installed_agent_starts_and_lists_its_models() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let agents = installed_agents(&search_path, None, &AgentConfig::default());
    let mut failed = Vec::new();
    for agent in agents {
        let settings = Settings {
            agents: vec![agent.clone()],
            store: Store::new(folder.path().join("state")),
            notes: folder.path().join("notes"),
            search_path: search_path.clone(),
            on_event: Box::new(|_| {}),
        };
        let tutor = Tutor::open(Project::open(folder.path()).unwrap(), settings).await.unwrap();
        match tutor.models().await {
            Ok(models) => println!("{}: {} models, now {:?}", agent.name, models.choices.len(), models.current),
            Err(error) => failed.push(format!("{}: {error}", agent.name)),
        }
        tutor.close().await.unwrap();
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Prints the course, two lessons and two guided replies about this repository. It uses the learner's own agent, so it costs a little:
/// `CODE_TUTOR_TRY=claude cargo test -p tutor-tests --test installed_agents two_lessons -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn teaches_two_lessons() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("CODE_TUTOR_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tutor = Tutor::open(Project::open(&repository).unwrap(), settings).await.unwrap();
    tutor.use_background("Python, some SQL").await.unwrap();
    tutor.start().await.unwrap();
    let started = std::time::Instant::now();
    let first = tutor.overview().course[0].id.clone();
    let mut last = first.clone();
    let mut lesson = Some(first);
    for _ in 0..2 {
        let id = lesson.expect("the agent gave a course with more than one lesson");
        while tutor.conversation(&id).live.is_some() {
            events.recv().await.unwrap();
        }
        println!(
            "\n=== after {:?}: {:#?}",
            started.elapsed(),
            tutor.overview().course.iter().map(|lesson| &lesson.title).collect::<Vec<_>>()
        );
        println!("{}", tutor.conversation(&id).messages.last().unwrap().text);
        while tutor.overview().planning {
            events.recv().await.unwrap();
        }
        println!("\n=== the next lesson is under way after {:?}", started.elapsed());
        lesson = tutor.finish_lesson(&id).await.unwrap();
        last = id;
    }
    for text in ["Let me work out the question myself.", "I don't know where to begin."] {
        tutor.say(&last, text).await.unwrap();
        while tutor.conversation(&last).live.is_some() {
            events.recv().await.unwrap();
        }
        println!("\n=== {text}\n{}", tutor.conversation(&last).messages.last().unwrap().text);
    }
    tutor.close().await.unwrap();
}

/// Prints the unfinished work in the repository CODE_TUTOR_PROJECT, and how long finding and copying it takes:
/// `CODE_TUTOR_PROJECT=~/git/shop cargo test -p tutor-tests --test installed_agents lists -- --ignored --nocapture`
#[tokio::test]
#[ignore = "needs a repository"]
async fn lists_changes() {
    let project = std::env::var("CODE_TUTOR_PROJECT").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let changes = Changes::new(folder.path().to_owned(), shell_path().await);
    let started = std::time::Instant::now();
    let list = changes.list(Path::new(&project)).await.unwrap();
    println!("{} changes after {:?}", list.found.len(), started.elapsed());
    for change in list.found.iter().take(12) {
        let FoundChange { name, base, commits, uncommitted_files, .. } = change;
        let started = std::time::Instant::now();
        let id = changes.freeze(Path::new(&project), &change.source, None).await.unwrap();
        let (copy, _) = changes.open(&id).await.unwrap();
        let took = started.elapsed();
        println!("{name}: since {base:?}, {commits} commits, {uncommitted_files} uncommitted, copied in {took:?}");
        println!("    {} files in {}", copy.files().len(), copy.root().display());
    }
}

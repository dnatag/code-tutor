//! Starts the agents that are installed on this computer, without asking them anything.
//! Run with `cargo test -p tutor-tests --test installed_agents -- --ignored --nocapture`.

use std::path::Path;

use tutor_core::{
    AgentConfig, AgentOptions, Changes, Doing, FactCheck, FoundChange, Frontier, Language, Lines, Profile, Project,
    Question, Reading, Settings, Source, Store, Tutor, installed_agents, shell_path,
};

#[tokio::test]
#[ignore = "needs real agents, and may download their adapters"]
async fn every_installed_agent_starts_and_lists_its_options() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let agents = installed_agents(&search_path, None, &AgentConfig::default());
    let mut failed = Vec::new();
    for agent in agents {
        let settings = Settings {
            agents: vec![agent.clone()],
            frontier: Frontier::default(),
            store: Store::new(folder.path().join("state")),
            notes: folder.path().join("notes"),
            search_path: search_path.clone(),
            on_event: Box::new(|_| {}),
        };
        let tutor = Tutor::open(Project::open(folder.path()).unwrap(), settings).await.unwrap();
        match tutor.options(&agent.id).await {
            Ok(AgentOptions { model: Some(model), thinking }) => {
                let levels =
                    thinking.map(|levels| levels.choices.into_iter().map(|level| level.name).collect::<Vec<_>>());
                let names: Vec<_> = model.choices.iter().take(4).map(|choice| &choice.name).collect();
                println!("{}: {} models, now {}, like {names:?}", agent.name, model.choices.len(), model.current);
                println!("    thinking: {levels:?}");
            }
            Ok(options) => failed.push(format!("{}: {options:?}", agent.name)),
            Err(error) => failed.push(format!("{}: {error}", agent.name)),
        }
        tutor.close().await.unwrap();
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Prints the course, two lessons and two guided replies about this repository. It uses the learner's own agent, so it costs a little:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents two_lessons -- --ignored --nocapture`
/// With `KNOW_WHY_LANGUAGE=zh`, it teaches somebody new to programming in Simplified Chinese, and with `zh-TW` in
/// Traditional Chinese.
#[tokio::test]
#[ignore = "asks a real model"]
async fn teaches_two_lessons() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    if let Ok(model) = std::env::var("KNOW_WHY_MODEL") {
        agents[0].model = Some(model);
    }
    if let Ok(level) = std::env::var("KNOW_WHY_THINKING") {
        agents[0].thinking = Some(level);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let repository = std::env::var("KNOW_WHY_PROJECT")
        .map_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), Into::into);
    let tutor = Tutor::open(Project::open(&repository).unwrap(), settings).await.unwrap();
    let language = Language::for_locale(&std::env::var("KNOW_WHY_LANGUAGE").unwrap_or_default());
    let (learner, replies) = match language {
        Language::SimplifiedChinese => (
            "我是编程新手，没有系统学过任何编程语言。我会让 AI 帮我写小程序，想看懂 AI 写出来的代码。",
            ["这个问题先别告诉我答案，我想自己想一想。", "我不知道从哪里开始。", "能画一张图给我看吗？"],
        ),
        Language::TraditionalChinese => (
            "我是程式新手，沒有系統地學過任何程式語言。我會請 AI 幫我寫小程式，想看懂 AI 寫出來的程式碼。",
            ["這個問題先別告訴我答案，我想自己想一想。", "我不知道從哪裡開始。", "可以畫一張圖給我看嗎？"],
        ),
        Language::English => (
            "Python, some SQL",
            ["Let me work out the question myself.", "I don't know where to begin.", "Can you show it as a diagram?"],
        ),
    };
    tutor.use_language(language);
    tutor.use_profile(&Profile::parse(learner)).await.unwrap();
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
            tutor
                .overview()
                .course
                .iter()
                .map(|lesson| (&lesson.title, lesson.angle, &lesson.why, &lesson.builds_on))
                .collect::<Vec<_>>()
        );
        println!("{}", tutor.conversation(&id).messages.last().unwrap().text);
        while tutor.conversation(&id).check == Some(FactCheck::Running) {
            events.recv().await.unwrap();
        }
        println!("\n=== checked after {:?}: {:#?}", started.elapsed(), tutor.conversation(&id).check);
        while tutor.overview().planning {
            events.recv().await.unwrap();
        }
        println!("\n=== the next lesson is under way after {:?}", started.elapsed());
        println!("offered: {:#?}\nideas: {:#?}", tutor.overview().offers, tutor.overview().ideas);
        lesson = tutor.finish_lesson(&id).await.unwrap();
        last = id;
    }
    for text in replies {
        tutor.say(&last, text).await.unwrap();
        while tutor.conversation(&last).live.is_some() {
            events.recv().await.unwrap();
        }
        println!("\n=== {text}\n{}", tutor.conversation(&last).messages.last().unwrap().text);
    }
    tutor.close().await.unwrap();
}

/// Prints the course that an agent plans for this repository, or for KNOW_WHY_PROJECT, without its lessons. Read it
/// after changing how lessons are chosen or ordered. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents plans_a_course -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn plans_a_course() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let repository = std::env::var("KNOW_WHY_PROJECT")
        .map_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), Into::into);
    let tutor = Tutor::open(Project::open(&repository).unwrap(), settings).await.unwrap();
    tutor.use_profile(&Profile::parse("Python, some SQL")).await.unwrap();
    tutor.start().await.unwrap();
    let first = tutor.overview().course[0].id.clone();
    while tutor.conversation(&first).live.is_some() || tutor.overview().planning {
        events.recv().await.unwrap();
    }
    let overview = tutor.overview();
    for (index, lesson) in overview.course.iter().enumerate() {
        println!("{}. {} | {:?} | {}", index + 1, lesson.title, lesson.angle, lesson.why);
    }
    for offer in &overview.offers {
        println!("MORE: {} | {:?} | {}", offer.title, offer.angle, offer.why);
    }
    tutor.close().await.unwrap();
    assert!(overview.course.len() > 1, "nothing was planned");
}

/// Prints the unfinished work in the repository KNOW_WHY_PROJECT, and how long finding and copying it takes:
/// `KNOW_WHY_PROJECT=~/git/shop cargo test -p tutor-tests --test installed_agents lists_changes -- --ignored --nocapture`
#[tokio::test]
#[ignore = "needs a repository"]
async fn lists_changes() {
    let project = std::env::var("KNOW_WHY_PROJECT").unwrap();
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

/// Prints the lesson about the unfinished work in this repository, or in KNOW_WHY_PROJECT. KNOW_WHY_CHANGE is the
/// name of a branch, and KNOW_WHY_BASE what to compare it with. With KNOW_WHY_STATE, the app can open the lesson
/// afterwards. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents teaches_a_change -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn teaches_a_change() {
    let variable = |name: &str| std::env::var(name).ok();
    let folder = tempfile::tempdir().unwrap();
    let state = variable("KNOW_WHY_STATE").map_or_else(|| folder.path().join("state"), Into::into);
    let project = variable("KNOW_WHY_PROJECT").unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../..").into());
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Some(wanted) = variable("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }

    let changes = Changes::new(state.join("changes"), search_path.clone());
    let source = match variable("KNOW_WHY_CHANGE") {
        Some(name) => Source::Branch { name },
        None => changes.list(Path::new(&project)).await.unwrap().found.remove(0).source,
    };
    let id = changes.freeze(Path::new(&project), &source, variable("KNOW_WHY_BASE").as_deref()).await.unwrap();
    let (copy, store) = changes.open(&id).await.unwrap();

    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let on_event = Box::new(move |event| sender.send(event).unwrap_or_default());
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store,
        notes: folder.path().join("notes"),
        search_path,
        on_event,
    };
    let tutor = Tutor::open(copy, settings).await.unwrap();
    tutor.use_profile(&Profile::parse("Python, some SQL")).await.unwrap();
    let started = std::time::Instant::now();
    tutor.start().await.unwrap();
    let lesson = tutor.overview().course[0].id.clone();
    while tutor.conversation(&lesson).live.is_some() {
        events.recv().await.unwrap();
    }
    let overview = tutor.overview();
    println!("=== {} after {:?}, {id}", overview.course[0].title, started.elapsed());
    println!("{}", tutor.conversation(&lesson).messages.last().unwrap().text);
    let files = overview.change.unwrap().files;
    let missed = files.iter().filter(|file| !file.in_lesson && file.set_aside.is_none());
    println!("\n=== not in the lesson: {:?}", missed.map(|file| &file.path).collect::<Vec<_>>());
    tutor.close().await.unwrap();
}

/// Prints this repository's `check_diagrams` explained in every way that the page offers. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents explains_lines -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn explains_lines_in_every_way() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let project = Project::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let path = "crates/tutor-core/src/tutor/diagrams.rs".to_owned();
    let file = project.read(&path).await.unwrap().lines;
    let start = file.iter().position(|line| line.contains("fn check_diagrams")).unwrap();
    let quote = file[start..file.len() - 1].join("\n");
    let lines = Lines { path, start: start + 1, end: file.len() - 1, quote, ..Lines::default() };
    let tutor = Tutor::open(project, settings).await.unwrap();
    tutor.use_profile(&Profile::parse("Python, some SQL")).await.unwrap();
    for question in [Question::Summary, Question::LineByLine, Question::Diagram] {
        let started = std::time::Instant::now();
        let id = tutor.explain(lines.clone(), &question, None).await.unwrap().id;
        let (mut corrected, mut steps) = (false, Vec::new());
        while let Some(live) = tutor.conversation(&id).live {
            corrected |= live.doing == Doing::Redrawing;
            let step = (live.doing, live.reading.map(|Reading { path, line }| format!("{path}:{line}")));
            if steps.last() != Some(&step) {
                steps.push(step);
            }
            events.recv().await.unwrap();
        }
        println!("\n=== {question:?} after {:?}, corrected: {corrected}, shown: {steps:?}", started.elapsed());
        println!("{}", tutor.conversation(&id).messages.last().unwrap().text);
    }
    tutor.close().await.unwrap();
}

/// Teaches a small project, changes its code, and prints how the lesson is corrected. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents checks_a_lesson_again -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn checks_a_lesson_again() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("till");
    std::fs::create_dir(&project).unwrap();
    let code = "\"\"\"Adds up what a customer pays.\"\"\"\n\nFREE_DELIVERY_FROM = 50\nDELIVERY = 5\n\n\n\
        def discount(price, is_member):\n    if is_member:\n        return price * 0.9\n    return price\n\n\n\
        def total(prices, is_member):\n    goods = sum(discount(price, is_member) for price in prices)\n    \
        if goods >= FREE_DELIVERY_FROM:\n        return goods\n    return goods + DELIVERY\n";
    std::fs::write(project.join("till.py"), code).unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let tutor = Tutor::open(Project::open(&project).unwrap(), settings).await.unwrap();
    tutor.start().await.unwrap();
    let id = tutor.overview().course[0].id.clone();
    let busy = |tutor: &Tutor| {
        let lesson = tutor.conversation(&id);
        lesson.live.is_some() || lesson.check == Some(FactCheck::Running)
    };
    while busy(&tutor) {
        events.recv().await.unwrap();
    }
    println!("{}\n\n=== {:#?}", tutor.conversation(&id).messages[1].text, tutor.conversation(&id).check);

    let changed = code.replace("price * 0.9", "price * 0.8").replace("goods >= FREE", "is_member or goods >= FREE");
    std::fs::write(project.join("till.py"), format!("# Prices are in euros.\n{changed}")).unwrap();
    println!("\n=== after the change: {:#?}", tutor.conversation(&id).since);
    tutor.check_lesson(&id).unwrap();
    while busy(&tutor) {
        events.recv().await.unwrap();
    }
    let lesson = tutor.conversation(&id);
    println!("\n=== {:#?} {:#?}\n\n{}", lesson.check, lesson.since, lesson.messages[1].text);
    tutor.close().await.unwrap();
}

/// Prints an explanation and then two comparisons with another way: one for a question of the learner, and one that the
/// agent finds by itself. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents compares_two_ways -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn compares_two_ways() {
    let folder = tempfile::tempdir().unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let project = Project::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let path = "crates/tutor-core/src/tutor/check.rs".to_owned();
    let file = project.read(&path).await.unwrap().lines;
    let start = file.iter().position(|line| line.contains("let request = prompt::judge")).unwrap();
    let quote = file[start..start + 2].join("\n");
    let lines = Lines { path, start: start + 1, end: start + 2, quote, ..Lines::default() };
    let tutor = Tutor::open(project, settings).await.unwrap();
    for wish in ["What happens to the corrections when the second reviewer fails?", ""] {
        let started = std::time::Instant::now();
        let id = tutor.explain(lines.clone(), &Question::Summary, None).await.unwrap().id;
        while tutor.conversation(&id).live.is_some() {
            events.recv().await.unwrap();
        }
        println!("\n=== explained\n{}", tutor.conversation(&id).messages.last().unwrap().text);
        tutor.another_way(&id, wish).await.unwrap();
        while tutor.conversation(&id).live.is_some() {
            events.recv().await.unwrap();
        }
        println!("\n=== {wish} after {:?}", started.elapsed());
        println!("{}", tutor.conversation(&id).messages.last().unwrap().text);
    }
    tutor.close().await.unwrap();
}

/// Prints the experiments that an agent suggests about a small project, does the first one and one of the learner's own,
/// and prints the notes file. It asks a real model:
/// `KNOW_WHY_TRY=claude cargo test -p tutor-tests --test installed_agents does_experiments -- --ignored --nocapture`
#[tokio::test]
#[ignore = "asks a real model"]
async fn does_experiments_in_the_lab() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("till");
    std::fs::create_dir(&project).unwrap();
    let code = "\"\"\"Adds up what a customer pays.\"\"\"\nimport json\n\nFREE_DELIVERY_FROM = 50\nDELIVERY = 5\n\n\n\
        def discount(price, is_member):\n    if is_member:\n        return price * 0.9\n    return price\n\n\n\
        def total(prices, is_member):\n    goods = sum(discount(price, is_member) for price in prices)\n    \
        if goods >= FREE_DELIVERY_FROM:\n        return goods\n    return goods + DELIVERY\n\n\n\
        def save(path, prices, is_member):\n    with open(path, \"w\") as file:\n        \
        json.dump({\"total\": total(prices, is_member)}, file)\n";
    std::fs::write(project.join("till.py"), code).unwrap();
    let search_path = shell_path().await;
    let mut agents = installed_agents(&search_path, None, &AgentConfig::default());
    if let Ok(wanted) = std::env::var("KNOW_WHY_TRY") {
        agents.retain(|agent| agent.id == wanted);
    }
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let settings = Settings {
        agents,
        frontier: Frontier::default(),
        store: Store::new(folder.path().join("state")),
        notes: folder.path().join("notes"),
        search_path,
        on_event: Box::new(move |event| sender.send(event).unwrap_or_default()),
    };
    let tutor = Tutor::open(Project::open(&project).unwrap(), settings).await.unwrap();
    tutor.use_profile(&Profile::parse("Python, some SQL")).await.unwrap();
    tutor.start().await.unwrap();
    let id = tutor.overview().course[0].id.clone();
    while tutor.conversation(&id).live.is_some() {
        events.recv().await.unwrap();
    }
    let started = std::time::Instant::now();
    tutor.lab_topics(&id).await.unwrap();
    while tutor.conversation(&id).live.is_some() {
        events.recv().await.unwrap();
    }
    let topics = tutor.conversation(&id).messages.last().unwrap().text.clone();
    println!("\n=== topics after {:?}\n{topics}", started.elapsed());
    assert!(topics.starts_with("```lab\n"), "the page would show no buttons");
    let first = topics.lines().nth(1).unwrap();
    let labs = [
        (first, "Only the price changes, nothing else notices."),
        ("What if saving never lost the old total? I'd catch the error and write the old total back.", ""),
    ];
    for (topic, guess) in labs {
        let started = std::time::Instant::now();
        tutor.lab(&id, topic, guess).await.unwrap();
        while tutor.conversation(&id).live.is_some() {
            events.recv().await.unwrap();
        }
        let answer = tutor.conversation(&id).messages.last().unwrap().text.clone();
        println!("\n=== {topic} {guess} after {:?}\n{answer}", started.elapsed());
        assert!(answer.contains("```diff"), "an experiment changes the code");
    }
    // The agent saves the notes again after an answer, and must not lose what the labs found.
    tutor
        .say(&id, "They pay the same, I think. And the total is only added up when it is saved, right?")
        .await
        .unwrap();
    while tutor.conversation(&id).live.is_some() {
        events.recv().await.unwrap();
    }
    println!("\n=== later\n{}", tutor.conversation(&id).messages.last().unwrap().text);
    tutor.close().await.unwrap();
    let files = std::fs::read_dir(folder.path().join("notes")).unwrap();
    let notes: String = files.map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap()).collect();
    println!("\n=== notes\n{notes}");
    let saved = notes.split_once("## Lab").map_or("", |(_, rest)| rest).split("\n## ").next().unwrap_or_default();
    assert_eq!(saved.matches("(read)").count().max(saved.matches("`read`").count()), 2, "an experiment is missing");
    assert_eq!(std::fs::read_to_string(project.join("till.py")).unwrap(), code);
}

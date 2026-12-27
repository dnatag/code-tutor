//! Runs a tutor against a real agent process, the way the app does.

#[cfg(test)]
mod app;
#[cfg(test)]
mod changes;
#[cfg(test)]
mod library;

use std::fs;

use tutor_core::{
    Aim, Angle, Doing, Error, FactCheck, Familiarity, Language, Lines, Note, Profile, Progress, Question, Reading,
    Refusal, Search, Since, Speaker, Tutor,
};

use crate::app::App;

fn body_of_add() -> Lines {
    Lines { path: "src/lib.rs".into(), start: 2, end: 3, quote: "    a + b\n}".into(), ..Lines::default() }
}

#[tokio::test]
async fn teaches_a_lesson_and_answers() {
    let mut app = App::new("").await;
    assert!(app.tutor.overview().course.is_empty());
    let lesson = app.start().await;
    assert!(lesson.starts_with("# Lesson 1"), "remarks before a tool call are left out: {lesson}");

    app.tutor.start().await.unwrap();
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2, "a course starts once");
    assert_eq!(app.say("lesson", " Next ").await, "Answered with the small model.");
    assert!(matches!(app.tutor.say("lesson", "  ").await, Err(Error::EmptyMessage)));
    assert!(matches!(app.tutor.say("none", "Hi").await, Err(Error::NoConversation)));
}

/// Whether an agent that was sent "echo" heard only that, and the note that comes with every message.
fn nothing_new(told: &str) -> bool {
    told.starts_with("(From the Know-Why app: the app draws") && told.matches("\n\n").count() == 1
}

#[tokio::test]
async fn an_agent_hears_the_instructions_once_and_the_background_when_it_changes() {
    let mut app = App::new("").await;
    app.tutor.use_profile(&Profile::parse("Python")).await.unwrap();
    app.start().await;
    app.settled().await;
    let told = app.say("lesson", "echo").await;
    assert!(!told.contains("# Know-Why") && told.contains("The course now"), "it wasn't there for the plan: {told}");
    assert!(nothing_new(&app.say("lesson", "echo").await));

    app.tutor.use_profile(&Profile::parse("Haskell")).await.unwrap();
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("changed what they said about themselves") && told.contains("Haskell"), "{told}");
    assert!(nothing_new(&app.say("lesson", "echo").await));
}

#[tokio::test]
async fn a_new_session_gets_the_instructions_and_the_transcript() {
    let mut app = App::new("").await;
    app.tutor.use_profile(&Profile::parse("Python")).await.unwrap();
    app.start().await;
    app.restart().await;
    assert_eq!(app.tutor.overview().profile.about, "Python");
    let told = app.say("lesson", "echo").await;
    for part in
        ["# Know-Why", "already read for you:\nPython", "LEARNER:\nTeach me this project.", "TUTOR:\n# Lesson 1"]
    {
        assert!(told.contains(part), "{part} is missing");
    }
}

#[tokio::test]
async fn an_experiment_is_suggested_and_done_in_the_chat_of_the_lesson() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let course = app.tutor.overview().course.len();
    app.tutor.lab_topics("lesson").await.unwrap();
    assert!(app.answer("lesson").await.starts_with("```lab\nWhat if"));
    assert_eq!(app.tutor.conversation("lesson").messages[2].note, Some(Note::LabTopics));
    assert!(matches!(app.tutor.lab("lesson", " ", "It stops").await, Err(Error::EmptyMessage)));

    app.tutor.lab("lesson", " echo ", " It stops\nat 255 ").await.unwrap();
    let told = app.answer("lesson").await;
    for part in ["# The lab", "Show them", "> echo", "> It stops\n> at 255"] {
        assert!(told.contains(part), "{part} is missing: {told}");
    }
    let asked = &app.tutor.conversation("lesson").messages[4];
    assert_eq!((asked.text.as_str(), &asked.note), ("echo", &Some(Note::Lab(Some("It stops\nat 255".into())))));

    app.tutor.lab("lesson", "What if it said why?", "").await.unwrap();
    assert!(app.answer("lesson").await.contains("```diff\n"));
    assert_eq!(app.tutor.overview().course.len(), course);

    // A new session hears what was tried and what they expected.
    app.restart().await;
    assert_eq!(app.tutor.conversation("lesson").messages[6].note, Some(Note::Lab(None)));
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("What they expected: It stops") && told.contains("They didn't guess"), "{told}");
}

#[tokio::test]
async fn a_question_about_lines_is_its_own_conversation() {
    for options in ["", "--fork"] {
        let mut app = App::new(options).await;
        app.start().await;
        let thread = app.tutor.explain(body_of_add(), &Question::LineByLine, Some("lesson")).await.unwrap();
        assert_eq!(thread.lines, body_of_add());
        app.answer(&thread.id).await;
        assert_eq!(app.tutor.conversation(&thread.id).messages[0].text, "Explain these lines");
        assert_eq!(app.tutor.conversation("lesson").messages.len(), 2);

        app.restart().await;
        let state = fs::read_dir(app.state_folder()).unwrap().next().unwrap().unwrap().path();
        let forked = fs::read_to_string(state).unwrap().contains("session/fork");
        assert_eq!(forked, options == "--fork", "a question starts from a copy of the lesson when it can");
        assert_eq!(app.tutor.overview().threads, std::slice::from_ref(&thread));
        app.tutor.remove(&thread.id).await.unwrap();
        assert!(app.tutor.overview().threads.is_empty());
        assert!(matches!(app.tutor.remove("lesson").await, Err(Error::LessonIsPermanent)));
    }
}

#[tokio::test]
async fn lines_can_be_compared_with_another_way() {
    let mut app = App::new("").await;
    app.start().await;
    let thread = app.tutor.explain(body_of_add(), &Question::LineByLine, Some("lesson")).await.unwrap();
    app.answer(&thread.id).await;
    app.tutor.another_way(&thread.id, " echo\nI want an error ").await.unwrap();
    let told = app.answer(&thread.id).await;
    for part in
        ["# Another way", "They say:\n\n> echo\n> I want an error", "lib.rs, lines 2 to 3", "do not touch the notes"]
    {
        assert!(told.contains(part), "{part} is missing: {told}");
    }
    let asked = &app.tutor.conversation(&thread.id).messages[2];
    assert_eq!((asked.text.as_str(), &asked.note), ("echo\nI want an error", &Some(Note::AnotherWay)));

    // Without a wish, the agent finds the other way.
    app.tutor.another_way(&thread.id, " ").await.unwrap();
    assert!(app.answer(&thread.id).await.contains("```diff\n"));
    assert!(app.tutor.another_way("lesson", "").await.is_err(), "a lesson has no lines to compare");

    // Only what is said after a comparison can change it.
    let rule = "answer with the whole comparison again";
    let told = app.say(&thread.id, "echo").await;
    assert!(told.contains(rule), "{told}");
    let other = app.tutor.explain(body_of_add(), &Question::LineByLine, Some("lesson")).await.unwrap();
    app.answer(&other.id).await;
    assert!(!app.say(&other.id, "echo").await.contains(rule), "nothing was compared here");

    // A new session hears that it was a comparison.
    app.restart().await;
    let told = app.say(&thread.id, "echo").await;
    assert!(told.contains("LEARNER:\n(Compare these lines with another way.)"), "{told}");
}

#[tokio::test]
async fn lines_can_be_shown_as_a_diagram() {
    let mut app = App::new("").await;
    app.start().await;
    let thread = app.tutor.explain(body_of_add(), &Question::Diagram, Some("lesson")).await.unwrap();
    let text = app.answer(&thread.id).await;
    assert!(text.contains("```diagram\n{\"parts\":[{") && text.contains("Add two numbers"), "{text}");
    let nothing = app.tutor.explain(body_of_add(), &Question::Own(" ".into()), Some("lesson")).await;
    assert!(matches!(nothing, Err(Error::EmptyMessage)), "{nothing:?}");
}

#[tokio::test]
async fn a_diagram_in_the_chat_is_drawn_by_the_app() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "draw it").await.unwrap();
    let text = app.answer("lesson").await;
    assert!(text.contains("```diagram\n{\"parts\":[{"), "{text}");
    let messages = app.tutor.conversation("lesson").messages;
    assert_eq!(messages[messages.len() - 2].text, "draw it"); // Without the app's own note.
}

#[tokio::test]
async fn a_question_is_about_the_lines_on_the_screen() {
    let mut app = App::new("").await;
    app.start().await;
    app.write("src/lib.rs", "// The agent has rewritten this file.\n");
    let thread = app.tutor.explain(body_of_add(), &Question::Own("echo".into()), Some("lesson")).await.unwrap();
    assert_eq!(thread.lines, body_of_add());
    let told = app.answer(&thread.id).await;
    assert!(told.contains("    a + b\n}") && !told.contains("rewritten"), "{told}");
}

#[tokio::test]
async fn an_answer_can_be_stopped() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "wait").await.unwrap();
    let writing = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| !live.text.is_empty());
    app.until("some text", writing).await;
    assert!(matches!(app.tutor.say("lesson", "Hello?").await, Err(Error::StillAnswering)));
    assert!(matches!(app.tutor.choose(&app.tutor.overview().agent, Some("large"), None).await, Err(Error::AgentBusy)));
    app.tutor.stop("lesson").unwrap();
    assert_eq!(app.answer("lesson").await, "Thinking about it\n\n*Stopped.*");
}

#[tokio::test]
async fn the_learner_sees_what_the_agent_does_before_it_answers() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "think").await.unwrap();
    let thinking = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| live.doing == Doing::Thinking);
    app.until("a thinking agent", thinking).await;
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;

    app.tutor.say("lesson", "read on").await.unwrap();
    let reading = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| live.reading.is_some());
    app.until("the name of the file", reading).await;
    // Another call follows that has no name yet.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let live = app.tutor.conversation("lesson").live.unwrap();
    assert_eq!((live.doing, live.reading), (Doing::Reading, Some(Reading { path: "src/lib.rs".into(), line: 2 })));
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;

    // A folder can't be shown, and the last file would be untrue.
    app.tutor.say("lesson", "look around").await.unwrap();
    app.until("the name of the file", reading).await;
    app.until("no file", |tutor| !reading(tutor)).await;
    assert_eq!(app.tutor.conversation("lesson").live.unwrap().doing, Doing::Reading);
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;
}

#[tokio::test]
async fn an_answer_stopped_before_the_agent_is_ready_never_starts() {
    let mut app = App::new("").await;
    app.tutor.start().await.unwrap();
    app.tutor.stop("lesson").unwrap();
    assert_eq!(app.answer("lesson").await, "*Stopped.*");
}

#[tokio::test]
async fn a_crashed_agent_is_reported_and_started_again() {
    let mut app = App::new("").await;
    app.start().await;
    let problem = app.say("lesson", "crash").await;
    assert!(problem.starts_with("**That didn't work.** scripted-agent failed"), "{problem}");
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
}

#[cfg(unix)]
#[tokio::test]
async fn a_project_that_the_app_may_not_read_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let allow = |mode| fs::set_permissions(app.path("shop"), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o311); // As macOS does it: the files are there, but the folder can't be listed.
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    let check = app.tutor.conversation("lesson").check;
    fs::set_permissions(app.path("shop"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(check, Some(FactCheck::Done { problem: Some(Error::NoAccess(_)), .. })), "{check:?}");
}

#[tokio::test]
async fn an_agent_that_needs_a_sign_in_says_so() {
    let mut app = App::new("--sign-in").await;
    let problem = app.start().await;
    assert!(problem.contains("scripted-agent needs you to sign in"), "{problem}");
}

#[tokio::test]
async fn the_chosen_model_and_thinking_are_used_now_and_after_a_restart() {
    let mut app = App::new("").await;
    app.start().await;
    let agent = app.tutor.overview().agent;
    let options = app.tutor.options(&agent).await.unwrap();
    assert_eq!(options.model.unwrap().current, "small");
    assert_eq!(options.thinking.unwrap().choices.len(), 2);
    assert!(matches!(app.tutor.choose(&agent, None, Some("max")).await, Err(Error::NotOffered(_))));

    app.tutor.choose(&agent, Some("large"), None).await.unwrap();
    assert_eq!(app.tutor.options(&agent).await.unwrap().thinking.unwrap().choices.len(), 3, "the model decides");
    app.tutor.choose(&agent, None, Some("max")).await.unwrap();
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model and max thinking.");
    let in_use = |app: &App| (app.tutor.overview().model.unwrap(), app.tutor.overview().thinking.unwrap());
    assert_eq!(in_use(&app), ("Large".into(), "Max".into()));

    app.restart().await;
    assert_eq!(in_use(&app), ("large".into(), "max".into()), "the agent hasn't told the names yet");
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model and max thinking.");

    app.tutor.choose(&agent, Some("small"), None).await.unwrap();
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
    assert_eq!(in_use(&app), ("Small".into(), "High".into()), "it can't think at the chosen level");
    assert!(matches!(app.tutor.choose("none", None, None).await, Err(Error::UnknownAgent)));
}

#[tokio::test]
async fn a_model_gets_a_checklist_for_lessons_only() {
    let mut app = App::new("--tell-list").await;
    assert_eq!(app.start().await, "Went through the list.");
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
}

#[tokio::test]
async fn a_frontier_model_gets_no_checklist() {
    let mut app = App::new("--tell-list").await;
    fs::create_dir_all(app.state_folder()).unwrap();
    fs::write(app.state_folder().join("agents.toml"), "frontier = ['small']").unwrap();
    app.restart().await;
    assert!(app.start().await.contains("# Lesson 1"));
}

#[tokio::test]
async fn looking_at_another_agent_changes_nothing() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.add_agent("mine", "small");
    app.restart().await;
    let before = app.tutor.overview();
    app.tutor.options("mine").await.unwrap();
    assert_eq!(app.tutor.overview(), before);
    app.tutor.choose("mine", Some("large"), None).await.unwrap();
    assert_eq!(app.tutor.overview().agent, "mine");
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model.");
}

#[tokio::test]
async fn an_agent_from_the_file_teaches_with_its_model() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.add_agent("mine", "large");
    app.restart().await;
    app.tutor.choose("mine", None, None).await.unwrap();
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model.");
    assert_eq!(app.tutor.overview().model.as_deref(), Some("Large"));

    app.add_agent("mine", "gone");
    app.restart().await;
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
    assert_eq!(app.tutor.overview().model.as_deref(), Some("Small"), "the page shows the model that answers");
}

#[tokio::test]
async fn closing_during_an_answer_keeps_what_was_said() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "wait").await.unwrap();
    app.restart().await;
    let last = app.tutor.conversation("lesson").messages.pop().unwrap();
    assert_eq!(last.from, Speaker::Tutor);
    assert_eq!(fs::read_dir(app.state_folder()).unwrap().count(), 1);
}

fn titles(app: &App) -> Vec<String> {
    app.tutor.overview().course.into_iter().map(|lesson| lesson.title).collect()
}

#[tokio::test]
async fn the_first_lesson_comes_before_the_course_and_the_next_one_is_written_ahead() {
    for options in ["", "--fork"] {
        let mut app = App::new(options).await;
        let first = app.start().await;
        assert!(!first.contains("course"), "the block with the course is taken out: {first}");
        app.settled().await;
        assert_eq!(titles(&app), ["What does add do?", "Who calls add?"]);
        assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
        assert_eq!(app.tutor.conversation("lesson").messages.len(), 2, "the learner sees nothing of the planning");
        app.restart().await;
        assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
    }
}

#[tokio::test]
async fn planning_begins_as_soon_as_the_first_lesson_is_there() {
    let mut app = App::new("--held-plan").await; // Otherwise it can be over before anybody looks.
    app.start().await;
    assert!(app.tutor.overview().planning);
    assert_eq!(titles(&app), ["What does add do?"]);
}

#[tokio::test]
async fn a_first_lesson_without_a_list_is_named_after_its_heading() {
    let mut app = App::new("--no-course").await;
    app.start().await;
    assert_eq!(titles(&app), ["What does add do?"]);
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn a_course_goes_from_lesson_to_lesson() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
    let written = app.tutor.conversation(&second);
    assert!(written.live.is_none() && written.messages[1].text.starts_with("# Lesson 2: Who calls add?"));
    assert_eq!(app.progress(), [Progress::Done, Progress::Started]);
    app.tutor.open_lesson(&second).await.unwrap();
    assert_eq!(app.tutor.conversation(&second).messages.len(), 2, "a lesson is written once");

    app.say(&second, "add a lesson").await;
    app.settled().await;
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?", "What is missing?"]);
    assert_eq!(app.progress(), [Progress::Done, Progress::Started, Progress::Ready]);
    assert!(matches!(app.tutor.remove(&second).await, Err(Error::LessonIsPermanent)));
    assert!(matches!(app.tutor.open_lesson("none").await, Err(Error::NoLesson)));

    let third = app.tutor.finish_lesson(&second).await.unwrap().unwrap();
    assert_eq!(app.tutor.finish_lesson(&third).await.unwrap(), None, "that was the last one");

    app.say(&third, "make it long").await;
    app.settled().await;
    assert_eq!(app.progress()[2..4], [Progress::Done, Progress::Ready], "a finished course goes on when it grows");
}

#[tokio::test]
async fn the_lesson_after_the_one_opened_last_is_always_written() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.say("lesson", "make it long").await;
    let ids: Vec<String> = app.tutor.overview().course.into_iter().map(|lesson| lesson.id).collect();

    app.tutor.open_lesson(&ids[3]).await.unwrap();
    app.answer(&ids[3]).await;
    app.settled().await;
    assert_eq!(app.progress()[2..], [Progress::New, Progress::Started, Progress::Ready], "after skipping ahead");
    app.tutor.open_lesson(&ids[1]).await.unwrap();
    app.settled().await;
    assert_eq!(app.progress()[2], Progress::Ready, "after going back");
    assert_eq!(app.tutor.overview().reading.as_ref(), Some(&ids[1]));
    app.restart().await;
    assert_eq!(app.tutor.overview().reading.as_ref(), Some(&ids[1]));
}

#[tokio::test]
async fn skipping_ahead_while_another_lesson_is_being_written() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.say("lesson", "make it long").await;
    let ids: Vec<String> = app.tutor.overview().course.into_iter().map(|lesson| lesson.id).collect();
    app.tutor.open_lesson(&ids[1]).await.unwrap();
    assert_eq!(app.progress()[2], Progress::Writing);
    app.tutor.open_lesson(&ids[3]).await.unwrap();
    app.until("the lesson after it", |tutor| tutor.overview().course[4].progress == Progress::Ready).await;
    assert_eq!(app.progress()[2], Progress::Ready);
}

#[tokio::test]
async fn a_plan_that_fails_can_be_asked_for_again() {
    let mut app = App::new("--no-plan").await;
    app.start().await;
    app.settled().await;
    assert_eq!(titles(&app).len(), 1);
    app.tutor.plan();
    assert!(app.tutor.overview().planning);
    app.settled().await;
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
}

#[tokio::test]
async fn work_ahead_never_stands_in_the_learners_way() {
    let mut app = App::new("--slow-plan").await;
    app.start().await;
    assert_eq!(app.say("lesson", "Hm").await, "Answered with the small model.");
    let thinking = |tutor: &Tutor| tutor.conversation("plan").live.is_some_and(|live| !live.text.is_empty());
    app.until("the plan", thinking).await;
    app.tutor.choose(&app.tutor.overview().agent, Some("large"), None).await.unwrap();
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready], "the plan started again with the new model");
}

#[tokio::test]
async fn work_ahead_goes_on_when_the_model_cannot_be_changed() {
    let mut app = App::new("--slow-plan --broken-model").await;
    app.start().await;
    let thinking = |tutor: &Tutor| tutor.conversation("plan").live.is_some_and(|live| !live.text.is_empty());
    app.until("the plan", thinking).await;
    let agent = app.tutor.overview().agent;
    assert!(matches!(app.tutor.choose(&agent, Some("broken"), None).await, Err(Error::Agent { .. })));
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn an_unfinished_plan_is_forgotten_when_the_app_closes() {
    let mut app = App::new("--slow-plan").await;
    app.start().await;
    app.restart().await;
    assert!(!app.tutor.overview().planning);
    assert_eq!(app.progress(), [Progress::Started]);
    app.tutor.open_lesson("lesson").await.unwrap();
    assert!(app.tutor.overview().planning, "opening the lesson again makes the plan");
}

#[tokio::test]
async fn a_lesson_hears_about_the_others_and_about_a_changed_course() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
    app.say(&second, "add a lesson").await;
    assert!(nothing_new(&app.say(&second, "echo").await), "it made the change itself");
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("do? | Main path | Every price goes through it. (finished)\n2. Who calls add? | Risk | A wrong total charges a customer too much. | after 1\n3. What is missing?"), "{told}");
    assert!(nothing_new(&app.say("lesson", "echo").await));

    app.restart().await;
    let told = app.say(&second, "echo").await;
    for part in ["The other lessons so far:\n\nLEARNER:\nTeach me this project.", "3. What is missing?"] {
        assert!(told.contains(part), "{part} is missing");
    }
}

#[tokio::test]
async fn a_lesson_cannot_be_finished_during_an_answer() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "wait").await.unwrap();
    assert!(matches!(app.tutor.finish_lesson("lesson").await, Err(Error::StillAnswering)));
    assert_eq!(app.progress()[0], Progress::Started);
}

#[tokio::test]
async fn the_course_says_why_it_has_each_lesson_and_what_it_could_have() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
    app.say(&second, "add a lesson").await; // This list has no reasons, so the ones from before stay.
    app.restart().await;
    let overview = app.tutor.overview();
    let reasons: Vec<_> = overview.course.iter().map(|lesson| lesson.why.as_str()).collect();
    assert_eq!(reasons, ["Every price goes through it.", "A wrong total charges a customer too much.", ""]);
    let offers: Vec<_> = overview.offers.iter().map(|one| (one.title.as_str(), one.angle)).collect();
    assert_eq!(offers, [("What is in the README?", Some(Angle::Surprise))]);
    let told = app.say(&second, "echo").await;
    assert!(told.contains("3. What is missing?\nMORE: What is in the README? | Surprise | It"), "{told}");
}

#[tokio::test]
async fn half_a_list_never_replaces_the_course() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.say("lesson", "add a lesson").await;
    app.settled().await;
    let before = app.tutor.overview().course;
    app.tutor.say("lesson", "stop halfway").await.unwrap();
    let writing = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| !live.text.is_empty());
    app.until("some text", writing).await;
    assert_eq!(app.tutor.conversation("lesson").live.unwrap().text, "Changing it.");
    assert_eq!(app.tutor.overview().course, before);
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.tutor.overview().course, before);
}

#[tokio::test]
async fn a_list_without_its_closing_fence_counts_when_the_answer_ends() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    assert_eq!(app.say("lesson", "forget the fence").await, "I added a lesson.");
    let titles: Vec<_> = app.tutor.overview().course.into_iter().map(|lesson| lesson.title).collect();
    assert!(titles.contains(&"Is it safe?".to_owned()), "{titles:?}");
}

#[tokio::test]
async fn a_lesson_can_be_written_again() {
    let (mut app, second) = App::studied("").await;
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    assert!(matches!(app.tutor.rebuild_lesson("lesson").await, Err(Error::StillAnswering)));
    assert!(matches!(app.tutor.rebuild_course().await, Err(Error::StillAnswering)));
    assert!(app.answer("lesson").await.starts_with("# Lesson 1: What does add do?"));
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2);
    assert_eq!(app.progress(), [Progress::Started, Progress::Started]);
    let overview = app.tutor.overview();
    assert_eq!(overview.threads.len(), 1, "the question about its code stays");
    assert_eq!(overview.reading.as_deref(), Some("lesson"));
    assert_eq!(app.tutor.conversation(&second).messages.len(), 2, "the other lesson stays");
    app.restart().await;
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2);
}

#[tokio::test]
async fn a_lesson_that_was_written_again_keeps_its_place_in_the_transcript() {
    let (mut app, second) = App::studied("").await;
    app.say(&second, "add a lesson").await;
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    app.answer("lesson").await;
    let third = app.tutor.finish_lesson(&second).await.unwrap().unwrap();
    app.answer(&third).await;
    app.restart().await;
    let told = app.say(&third, "echo").await;
    let place = |text: &str| told.find(text).unwrap_or_else(|| panic!("{text} is missing: {told}"));
    assert!(place("LEARNER:\nTeach me lesson 1") < place("LEARNER:\nTeach me lesson 2"));
}

#[tokio::test]
async fn a_question_goes_on_with_the_lesson_that_was_written_again() {
    for options in ["", "--fork"] {
        let (mut app, _) = App::studied(options).await;
        let question = app.tutor.overview().threads[0].id.clone();
        let told = app.say(&question, "echo").await;
        assert!(!told.contains("This conversation so far"), "its session goes on: {told}");
        app.tutor.rebuild_lesson("lesson").await.unwrap();
        app.answer("lesson").await;
        let told = app.say(&question, "echo").await;
        for part in ["Teach me lesson 1", "This conversation so far:\n\nLEARNER:\nSummarize these lines", "a + b"] {
            assert!(told.contains(part), "{part} is missing: {told}");
        }
        assert!(!told.contains("It overflows"), "the old lesson is gone: {told}");
    }
}

#[tokio::test]
async fn later_lessons_know_what_was_asked_about_lines() {
    let (mut app, second) = App::studied("").await;
    app.restart().await;
    let question = app.tutor.explain(body_of_add(), &Question::Own("echo".into()), Some(&second)).await.unwrap();
    let told = app.answer(&question.id).await;
    assert!(!told.contains("also asked about these lines"), "only lessons get the list: {told}");
    let told = app.say(&second, "echo").await;
    assert!(told.contains("- src/lib.rs, at \"a + b\": Summarize these lines"), "{told}");
}

#[tokio::test]
async fn a_lesson_that_cannot_be_written_again_comes_back() {
    let (mut app, _) = App::studied("--crash-again").await;
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    let problem = app.answer("lesson").await;
    assert!(problem.contains("still the earlier version"), "{problem}");
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 5);
    assert_eq!(app.progress(), [Progress::Done, Progress::Started]);
    assert_eq!(app.tutor.overview().threads.len(), 1);
}

#[tokio::test]
async fn the_course_can_start_again() {
    let (mut app, second) = App::studied("").await;
    let notes = app.path("notes/shop.md");
    let mut text = fs::read_to_string(&notes).unwrap();
    text.push_str("They know what add does.\n");
    fs::write(&notes, text).unwrap();

    app.tutor.rebuild_course().await.unwrap();
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;
    assert_eq!(app.progress(), [Progress::Done, Progress::Started], "stopping keeps the old course");
    assert_eq!(app.tutor.overview().offers.len(), 1);
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 4);
    assert!(fs::read_to_string(&notes).unwrap().contains("They know"));

    app.tutor.rebuild_course().await.unwrap();
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
    assert!(app.tutor.overview().threads.is_empty());
    assert!(app.tutor.conversation(&second).messages.is_empty());
    assert!(!fs::read_to_string(&notes).unwrap().contains("They know"));
}

#[cfg(unix)]
#[tokio::test]
async fn the_notes_stay_when_the_new_course_cannot_be_saved() {
    use std::os::unix::fs::PermissionsExt;

    let (mut app, _) = App::studied("--bad-diagram").await;
    let notes = app.path("notes/shop.md");
    let text = format!("{}They know what add does.\n", fs::read_to_string(&notes).unwrap());
    fs::write(&notes, &text).unwrap();
    app.write("hold", ""); // Otherwise the correction can be over before anybody looks.
    app.tutor.rebuild_course().await.unwrap();
    let drawing = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| live.doing == Doing::Redrawing);
    app.until("the end of the new lesson", drawing).await;
    let state = app.state_folder();
    let allow = |mode| fs::set_permissions(&state, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    fs::remove_file(app.path("shop/hold")).unwrap();
    app.answer("lesson").await;
    app.settled().await;
    allow(0o700);
    let messages = app.tutor.conversation("lesson").messages;
    assert!(messages.iter().any(|message| matches!(message.note, Some(Note::NotSaved(_)))), "{messages:?}");
    assert!(app.tutor.overview().threads.is_empty(), "the new course has begun");
    assert_eq!(fs::read_to_string(&notes).unwrap(), text);
}

#[tokio::test]
async fn a_crash_while_writing_again_loses_nothing() {
    let (mut app, _) = App::studied("").await;
    app.tutor.rebuild_course().await.unwrap();
    // The file as it is while the new lesson is being written.
    let file = fs::read_dir(app.state_folder()).unwrap().next().unwrap().unwrap().path();
    let saved = fs::read_to_string(&file).unwrap();
    assert!(saved.contains("\"replaced\""));
    app.tutor.close().await.unwrap();
    fs::write(&file, saved).unwrap();
    app.reopen().await;
    assert_eq!(app.progress(), [Progress::Done, Progress::Started]);
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 4);
}

#[tokio::test]
async fn a_lesson_is_checked_and_corrected() {
    let mut app = App::new("--wrong --fork").await;
    app.start().await;
    app.settled().await;
    let lesson = app.tutor.conversation("lesson");
    assert!(lesson.messages[1].text.contains("it adds two small numbers."), "{}", lesson.messages[1].text);
    let Some(FactCheck::Done { corrections, .. }) = lesson.check else { panic!("{:?}", lesson.check) };
    assert_eq!(corrections.iter().map(|found| found.applied).collect::<Vec<_>>(), [true, false]);

    // The sessions that know the old text hear about it once.
    let thread = app.tutor.explain(body_of_add(), &Question::Own("echo".into()), Some("lesson")).await.unwrap();
    assert!(app.answer(&thread.id).await.contains("The learner sees it corrected"));
    assert!(app.say("lesson", "echo").await.contains("The learner sees it corrected"));
    assert!(nothing_new(&app.say("lesson", "echo").await));

    app.restart().await;
    assert!(matches!(app.tutor.conversation("lesson").check, Some(FactCheck::Done { .. })));
}

#[tokio::test]
async fn a_check_that_fails_can_be_done_again() {
    let mut app = App::new("--no-check").await;
    app.start().await;
    app.settled().await;
    let check = |app: &App| app.tutor.conversation("lesson").check;
    assert!(matches!(check(&app), Some(FactCheck::Missing { problem: Some(_) })), "{:?}", check(&app));
    assert_eq!(app.progress().len(), 2, "the course goes on");
    app.tutor.check_lesson("lesson").unwrap();
    assert_eq!(check(&app), Some(FactCheck::Running));
}

/// The old agent may have no quota left, and changing it is how the learner fixes that.
#[tokio::test]
async fn checks_go_to_the_agent_that_the_learner_changes_to() {
    // The old agent would find a mistake, and the new one has no such option.
    for options in ["--slow-check --wrong", "--no-check --wrong"] {
        let mut app = App::new(options).await;
        fs::create_dir_all(app.state_folder()).unwrap();
        app.add_agent("mine", "small");
        app.restart().await;
        app.start().await;
        app.until("the end of the first check", |tutor| {
            let failed = matches!(tutor.conversation("lesson").check, Some(FactCheck::Missing { problem: Some(_) }));
            !tutor.overview().planning && (failed || options.starts_with("--slow-check"))
        })
        .await;
        app.tutor.choose("mine", None, None).await.unwrap();
        app.settled().await;
        let check = app.tutor.conversation("lesson").check;
        assert_eq!(check, Some(FactCheck::Done { corrections: vec![], problem: None }), "{options}");
        assert_eq!(app.progress(), [Progress::Started, Progress::Ready], "{options}");
    }
}

#[tokio::test]
async fn a_check_under_way_begins_again_with_another_model_but_not_with_other_thinking() {
    let mut app = App::new("--slow-check").await;
    app.start().await;
    app.until("the plan", |tutor| !tutor.overview().planning).await;
    app.restart().await; // Now the agent hasn't said what its models are called.
    app.tutor.check_lesson("lesson").unwrap();
    let agent = app.tutor.overview().agent;
    app.tutor.choose(&agent, None, Some("low")).await.unwrap();
    app.tutor.choose(&agent, Some("small"), None).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await; // Until a new check would have ended.
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Running), "it has this model already");
    app.tutor.choose(&agent, Some("large"), None).await.unwrap();
    app.settled().await;
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Done { corrections: vec![], problem: None }));
}

#[tokio::test]
async fn questions_asked_before_the_check_hear_about_it_too() {
    let mut app = App::new("--no-check --wrong").await;
    app.start().await;
    app.settled().await;
    let thread = app.tutor.explain(body_of_add(), &Question::Own("echo".into()), Some("lesson")).await.unwrap();
    app.answer(&thread.id).await;
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    // The lesson's own chat hears about it, and then another check finds nothing.
    assert!(app.say("lesson", "echo").await.contains("Now: it adds two small numbers."));
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    let told = app.say(&thread.id, "echo").await;
    assert!(told.contains("Now: it adds two small numbers."), "{told}");
    assert!(!told.contains("Now: y"), "the learner doesn't see that one: {told}");
    assert!(!app.say(&thread.id, "echo").await.contains("The learner sees it corrected"));
}

#[tokio::test]
async fn a_lesson_written_again_gets_its_own_check() {
    let mut app = App::new("--slow-check").await;
    app.start().await;
    app.until("the plan", |tutor| !tutor.overview().planning).await;
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Running));
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Done { corrections: vec![], problem: None }));
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn a_lesson_written_ahead_goes_with_the_one_before_it() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.overview().course[1].id.clone();
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    assert!(app.tutor.conversation(&second).messages.is_empty());
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn a_check_of_a_lesson_that_is_gone_ends_with_it() {
    let mut app = App::new("--slow-second-check").await;
    app.start().await;
    app.until("the second lesson", |tutor| tutor.overview().course.last().unwrap().progress == Progress::Ready).await;
    let second = app.tutor.overview().course[1].id.clone();
    assert_eq!(app.tutor.conversation(&second).check, Some(FactCheck::Running));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await; // Until the agent has been asked.
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.tutor.conversation(&second).check, Some(FactCheck::Done { corrections: vec![], problem: None }));
}

#[tokio::test]
async fn nothing_begins_while_who_answers_is_changed() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let agent = app.tutor.overview().agent;
    let (chosen, second, rebuilt, said) = tokio::join!(
        app.tutor.choose(&agent, Some("large"), None),
        app.tutor.choose(&agent, Some("small"), None),
        app.tutor.rebuild_lesson("lesson"),
        app.tutor.say("lesson", "Hm"),
    );
    chosen.unwrap();
    assert!(matches!((second, rebuilt, said), (Err(Error::Paused), Err(Error::Paused), Err(Error::Paused))));
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model.");
}

#[tokio::test]
async fn an_agent_that_never_starts_is_in_nobodys_way() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let file = app.state_folder().join("agents.toml");
    let command = if cfg!(windows) { "'ping', '-n', '100', 'localhost'" } else { "'sleep', '100'" };
    fs::write(&file, format!("[[agent]]\nid = 'mine'\ncommand = [{command}]\n")).unwrap();
    app.restart().await;
    let tutor = app.tutor.clone();
    let looking = tokio::spawn(async move { tutor.options("mine").await });
    tokio::task::yield_now().await;
    assert_eq!(app.say("lesson", "Next").await, "Answered with the small model.");
    let started = std::time::Instant::now();
    app.restart().await;
    assert!(started.elapsed().as_secs() < 5);
    assert!(matches!(looking.await.unwrap(), Err(Error::Closed)));
}

#[tokio::test]
async fn a_course_in_another_order_can_start_again() {
    let (mut app, _) = App::studied("").await;
    app.say("lesson", "turn it around").await;
    assert_eq!(app.tutor.overview().course[1].id, "lesson");
    app.tutor.rebuild_course().await.unwrap();
    app.answer("lesson").await;
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn closing_during_a_check_starts_nothing_new() {
    let mut app = App::new("--slow-check").await;
    app.start().await;
    app.until("the plan", |tutor| !tutor.overview().planning).await;
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Running));
    assert_eq!(app.progress(), [Progress::Started, Progress::New], "the next lesson waits for the check");
    let started = std::time::Instant::now();
    app.restart().await;
    assert!(started.elapsed().as_secs() < 5);
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Missing { problem: None }));
}

#[tokio::test]
async fn what_the_learner_wants_from_a_project_stays_with_it() {
    let mut app = App::new("").await;
    let aim = Aim { familiarity: Some(Familiarity::Steers), goal: "Decide what to build".to_owned() };
    app.tutor.use_aim(aim.clone()).await.unwrap();
    app.start().await;
    app.restart().await;
    assert_eq!(app.tutor.overview().aim, aim);
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("agents write the code") && told.contains("this course: Decide what to build"), "{told}");
}

#[tokio::test]
async fn the_learner_adds_moves_and_skips_lessons() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let offer = app.tutor.overview().offers[0].id.clone();
    app.tutor.add_lesson(&offer).await.unwrap();
    app.tutor.move_lesson(&offer, true).await.unwrap();
    app.tutor.move_lesson(&offer, false).await.unwrap();
    app.tutor.move_lesson(&offer, true).await.unwrap();
    assert_eq!(titles(&app), ["What does add do?", "What is in the README?", "Who calls add?"]);
    assert!(matches!(app.tutor.move_lesson(&offer, true).await, Err(Error::LessonOpened)));
    assert!(matches!(app.tutor.refuse_lesson("lesson", Refusal::Skipped).await, Err(Error::LessonOpened)));
    assert_eq!(app.progress(), [Progress::Started, Progress::New, Progress::Ready], "nothing is written meanwhile");

    app.tutor.choose_lessons(false);
    app.settled().await;
    assert_eq!(app.progress()[1], Progress::Ready);
    app.tutor.refuse_lesson(&offer, Refusal::Skipped).await.unwrap();
    app.restart().await;
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?"]);
    assert_eq!(app.tutor.overview().offers[0].refused, Some(Refusal::Skipped));
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("SKIPPED: What is in the README?"), "{told}");
    assert!(!told.contains("Lesson 2: What is in the README?"), "a skipped lesson isn't in the transcript: {told}");

    app.tutor.add_lesson(&offer).await.unwrap();
    assert_eq!(app.progress()[2], Progress::Ready, "it was already written");
}

#[tokio::test]
async fn a_course_with_one_lesson_left_is_not_planned_again() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.overview().course[1].id.clone();
    app.tutor.refuse_lesson(&second, Refusal::Skipped).await.unwrap();
    app.tutor.choose_lessons(false);
    app.settled().await;
    assert_eq!(titles(&app), ["What does add do?"]);
}

#[tokio::test]
async fn a_list_that_comes_late_keeps_what_the_learner_chose() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.tutor.say("lesson", "add a lesson slowly").await.unwrap();
    // What they choose before the agent is asked, it is told.
    app.until("the agent to begin", |tutor| {
        tutor.conversation("lesson").live.is_some_and(|live| !live.text.is_empty())
    })
    .await;
    let overview = app.tutor.overview();
    let (second, offer) = (overview.course[1].id.clone(), overview.offers[0].id.clone());
    app.tutor.refuse_lesson(&second, Refusal::Known).await.unwrap();
    app.tutor.add_lesson(&offer).await.unwrap();
    app.answer("lesson").await;
    assert_eq!(titles(&app), ["What does add do?", "What is in the README?", "What is missing?"]);
    assert_eq!(app.tutor.overview().offers[0].refused, Some(Refusal::Known));
    app.settled().await;
    assert!(app.say("lesson", "echo").await.contains("KNOWN: Who calls add?"), "its own list said otherwise");

    app.say("lesson", "add a lesson").await;
    let back = app.tutor.overview().course.into_iter().find(|lesson| lesson.title == "Who calls add?").unwrap();
    assert_eq!((back.id, back.progress), (second, Progress::Ready), "they asked for it, and it was already written");
}

#[tokio::test]
async fn choices_stay_when_writing_a_lesson_again_fails() {
    let mut app = App::new("--crash-again").await;
    app.start().await;
    app.settled().await;
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    let overview = app.tutor.overview();
    let second = overview.course[1].id.clone();
    app.tutor.refuse_lesson(&second, Refusal::Skipped).await.unwrap();
    app.tutor.add_lesson(&overview.offers[0].id).await.unwrap();
    app.answer("lesson").await;
    let overview = app.tutor.overview();
    assert_eq!(titles(&app), ["What does add do?", "What is in the README?"]);
    let offers: Vec<_> = overview.offers.iter().map(|offer| (offer.id.as_str(), offer.refused)).collect();
    assert_eq!(offers, [(second.as_str(), Some(Refusal::Skipped))]);
}

#[tokio::test]
async fn a_search_during_the_first_lesson_does_not_replace_the_plan() {
    let mut app = App::new("").await;
    app.tutor.start().await.unwrap();
    app.tutor.find_lessons("negative prices").unwrap();
    app.answer("lesson").await;
    app.until("the plan", |tutor| tutor.overview().course.len() == 2).await;
    app.settled().await;
    let offers: Vec<_> = app.tutor.overview().offers.into_iter().map(|offer| offer.title).collect();
    assert_eq!(offers, ["What is in the README?", "What if a price is negative?"]);
}

#[tokio::test]
async fn a_tiny_project_is_planned_once() {
    let mut app = App::new("--tiny").await;
    app.start().await;
    app.until("the plan", |tutor| tutor.overview().planned).await;
    app.settled().await;
    app.tutor.choose_lessons(false);
    app.tutor.plan();
    assert!(!app.tutor.overview().planning);
}

#[tokio::test]
async fn no_lesson_is_written_while_the_list_is_open() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.tutor.choose_lessons(true);
    let overview = app.tutor.overview();
    app.tutor.refuse_lesson(&overview.course[1].id, Refusal::Skipped).await.unwrap();
    app.tutor.add_lesson(&overview.offers[0].id).await.unwrap();
    app.tutor.find_lessons("negative prices").unwrap();
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::New]);
    app.tutor.choose_lessons(false);
    app.settled().await;
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready]);
}

#[tokio::test]
async fn the_agent_hears_what_the_learner_knows_already() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let overview = app.tutor.overview();
    assert_eq!(overview.ideas[0].name, "Integer overflow");
    assert_eq!(overview.course[1].builds_on, ["What does add do?"]);
    app.tutor.refuse_lesson(&overview.course[1].id, Refusal::Known).await.unwrap();
    app.restart().await;
    assert_eq!(app.tutor.overview().ideas, overview.ideas);
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("KNOWN: Who calls add?"), "{told}");
}

#[tokio::test]
async fn the_agent_offers_lessons_about_what_the_learner_wants() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.tutor.find_lessons("negative prices").unwrap();
    app.settled().await;
    let overview = app.tutor.overview();
    assert_eq!((overview.search, overview.course.len()), (Search::Idle, 2), "it only offers");
    assert_eq!(overview.offers[0].title, "What if a price is negative?");
    assert_eq!(overview.offers.len(), 2);

    app.tutor.find_lessons("nothing like this").unwrap();
    app.settled().await;
    let overview = app.tutor.overview();
    assert_eq!((overview.search, overview.offers.len()), (Search::Nothing, 2));
}

#[tokio::test]
async fn a_lesson_can_be_skipped_while_it_is_written_and_a_search_runs() {
    let mut app = App::new("--slow-lesson").await;
    app.start().await;
    let writing = |tutor: &Tutor| {
        let course = tutor.overview().course;
        let live = course.get(1).and_then(|lesson| tutor.conversation(&lesson.id).live);
        live.is_some_and(|live| !live.text.is_empty())
    };
    app.until("the second lesson", writing).await;
    app.tutor.choose_lessons(true);
    let overview = app.tutor.overview();
    app.tutor.add_lesson(&overview.offers[0].id).await.unwrap();
    app.tutor.find_lessons("negative prices").unwrap();
    // The agent gets the search before the learner goes on.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    app.tutor.refuse_lesson(&overview.course[1].id, Refusal::Skipped).await.unwrap();
    app.tutor.choose_lessons(false);
    app.until("the next lesson", |tutor| tutor.overview().course[1].progress == Progress::Ready).await;
    let overview = app.tutor.overview();
    assert_eq!((overview.search, titles(&app).len()), (Search::Idle, 2));
    let offers: Vec<_> = overview.offers.into_iter().map(|offer| offer.title).collect();
    assert_eq!(offers, ["What if a price is negative?", "Who calls add?"]);
}

#[tokio::test]
async fn a_list_that_nobody_asked_for_only_adds_lessons() {
    let mut app = App::new("--unasked-list").await;
    app.start().await;
    app.settled().await;
    app.say("lesson", "make it long").await;
    app.settled().await;
    app.tutor.choose_lessons(true);
    let course = app.tutor.overview().course;
    app.tutor.find_lessons("negative prices").unwrap();
    app.settled().await;
    let found = app.tutor.overview().offers.into_iter().find(|offer| offer.title.contains("negative")).unwrap();
    app.tutor.add_lesson(&found.id).await.unwrap();
    app.tutor.move_lesson(&course.last().unwrap().id, true).await.unwrap();
    let chosen = titles(&app);
    app.tutor.choose_lessons(false);
    app.tutor.open_lesson(&course[1].id).await.unwrap();
    app.settled().await;
    assert_eq!(app.progress()[2], Progress::Ready);
    assert_eq!(titles(&app), chosen);

    app.say("lesson", "turn it around").await;
    let overview = app.tutor.overview();
    let known: Vec<_> = titles(&app).into_iter().chain(overview.offers.into_iter().map(|offer| offer.title)).collect();
    assert!(chosen.iter().all(|title| known.contains(title)), "what the agent left out can be added again: {known:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_check_can_be_done_again_after_closing_failed() {
    use std::os::unix::fs::PermissionsExt;

    let mut app = App::new("--slow-check").await;
    app.start().await;
    app.until("the check", |tutor| tutor.conversation("lesson").check == Some(FactCheck::Running)).await;
    let allow = |mode| fs::set_permissions(app.state_folder(), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    app.tutor.close().await.unwrap_err();
    allow(0o700);
    assert_eq!(app.tutor.conversation("lesson").check, Some(FactCheck::Missing { problem: None }));
}

/// Lets the agent send the answers that it holds back.
async fn let_go(app: &mut App) {
    let lines = Lines { path: "src/lib.rs".into(), start: 2, end: 2, quote: "    a + b".into(), ..Lines::default() };
    let thread =
        app.tutor.explain(lines, &Question::Own("let go".into()), Some("lesson")).await.expect("it can be asked");
    app.answer(&thread.id).await;
}

#[tokio::test]
async fn the_next_lesson_waits_for_the_answer_in_this_one() {
    let mut app = App::new("--held-plan").await;
    app.start().await;
    app.tutor.say("lesson", "wait").await.unwrap();
    let_go(&mut app).await;
    app.until("the plan", |tutor| tutor.overview().planned).await;
    assert_eq!(app.progress(), [Progress::Started, Progress::New]);
}

#[tokio::test]
async fn a_plan_and_a_chat_keep_each_others_lessons() {
    let all = |titles: Vec<String>| {
        let mut titles = titles;
        titles.sort();
        assert_eq!(titles, ["How are prices rounded?", "What does add do?", "Who calls add?"]);
    };
    let planning = |tutor: &Tutor| tutor.overview().planning;

    let mut app = App::new("--held-plan").await;
    app.start().await;
    app.until("the plan", planning).await;
    // The agent has the plan's request before the chat's.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    app.say("lesson", "add a lesson about rounding").await;
    let_go(&mut app).await;
    app.settled().await;
    all(titles(&app));

    let mut app = App::new("--held-plan").await;
    app.start().await;
    app.until("the plan", planning).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    app.tutor.say("lesson", "hold a lesson about rounding").await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let_go(&mut app).await;
    app.answer("lesson").await;
    app.settled().await;
    all(titles(&app));
}

#[tokio::test]
async fn a_lesson_that_the_agent_takes_off_is_offered_once() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let offer = app.tutor.overview().offers[0].id.clone();
    app.tutor.add_lesson(&offer).await.unwrap();
    app.say("lesson", "take the README out").await;
    let offers: Vec<_> = app.tutor.overview().offers.into_iter().map(|offer| offer.title).collect();
    assert_eq!(offers, ["What is in the README?"]);
}

#[tokio::test]
async fn a_lesson_that_comes_back_while_it_is_stopped_is_written_anew() {
    let mut app = App::new("--slow-lesson --slow-cancel").await;
    app.start().await;
    let writing = |tutor: &Tutor| {
        let course = tutor.overview().course;
        let live = course.get(1).and_then(|lesson| tutor.conversation(&lesson.id).live);
        live.is_some_and(|live| !live.text.is_empty())
    };
    app.until("the second lesson", writing).await;
    app.tutor.choose_lessons(true);
    let second = app.tutor.overview().course[1].id.clone();
    app.tutor.refuse_lesson(&second, Refusal::Skipped).await.unwrap();
    app.tutor.add_lesson(&app.tutor.overview().offers[0].id).await.unwrap();
    let again = app.tutor.overview().course[1].id.clone();
    assert_ne!(again, second);
    app.tutor.choose_lessons(false);
    app.until("it to be written again", writing).await;
    assert_eq!(app.tutor.overview().course[1].id, again);
    assert!(app.tutor.conversation(&second).messages.is_empty());
}

#[tokio::test]
async fn the_next_lesson_is_written_after_a_failed_search() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.tutor.choose_lessons(true);
    let overview = app.tutor.overview();
    app.tutor.refuse_lesson(&overview.course[1].id, Refusal::Skipped).await.unwrap();
    app.tutor.add_lesson(&overview.offers[0].id).await.unwrap();
    app.tutor.find_lessons("say nothing").unwrap();
    app.tutor.choose_lessons(false);
    app.until("the next lesson", |tutor| tutor.overview().course[1].progress == Progress::Ready).await;
    assert!(matches!(app.tutor.overview().search, Search::Failed(_)));
}

#[tokio::test]
async fn a_new_course_leaves_out_what_the_learner_took_off() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.overview().course[1].id.clone();
    app.tutor.refuse_lesson(&second, Refusal::Known).await.unwrap();
    app.tutor.rebuild_course().await.unwrap();
    app.answer("lesson").await;
    app.until("the plan", |tutor| tutor.overview().planned).await;
    assert_eq!(titles(&app), ["What does add do?"]);
    assert!(app.tutor.overview().offers.iter().any(|offer| offer.refused == Some(Refusal::Known)));
}

#[tokio::test]
async fn a_course_is_planned_also_when_the_learner_was_first_to_add_a_lesson() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    // As in the first course, but with something to add while the first lesson is written.
    let second = app.tutor.overview().course[1].id.clone();
    app.tutor.refuse_lesson(&second, Refusal::Skipped).await.unwrap();
    app.tutor.rebuild_course().await.unwrap();
    let skipped = app.tutor.overview().offers[0].id.clone();
    app.tutor.add_lesson(&skipped).await.unwrap();
    app.answer("lesson").await;
    app.until("the plan", |tutor| tutor.overview().planned).await;
    app.settled().await;
    let overview = app.tutor.overview();
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?"]);
    assert_eq!((overview.ideas.len(), overview.offers[0].title.as_str()), (1, "What is in the README?"));
}

#[tokio::test]
async fn a_failed_plan_is_made_later_although_a_lesson_was_added() {
    let mut app = App::new("--no-plan").await;
    app.start().await;
    app.settled().await;
    app.tutor.find_lessons("negative prices").unwrap();
    app.settled().await;
    let found = app.tutor.overview().offers[0].id.clone();
    app.tutor.add_lesson(&found).await.unwrap();
    app.tutor.plan();
    assert!(app.tutor.overview().planning);
}

#[tokio::test]
async fn a_plan_that_sends_two_lists_counts_once() {
    let mut app = App::new("--two-plans").await;
    app.start().await;
    app.settled().await;
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?"]);
}

#[tokio::test]
async fn a_written_lesson_can_be_taken_off_in_the_chat() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    let second = app.tutor.overview().course[1].id.clone();
    app.say("lesson", "take the second out").await;
    assert_eq!(titles(&app), ["What does add do?"]);
    app.tutor.add_lesson(&second).await.unwrap();
    assert_eq!(app.progress(), [Progress::Started, Progress::Ready], "it is still written");
}

#[tokio::test]
async fn a_lesson_says_when_its_code_has_changed_and_can_be_checked_again() {
    let mut app = App::new("--wrong").await;
    app.start().await;
    app.settled().await;
    let code = fs::read_to_string(app.tutor.project().root().join("src/lib.rs")).unwrap();
    let lesson = app.tutor.conversation("lesson");
    assert_eq!(lesson.since, Some(Since::default()));
    assert!(app.tutor.outdated_lessons().is_empty());

    app.write("src/lib.rs", &format!("// New\n{code}"));
    let lesson = app.tutor.conversation("lesson");
    assert!(lesson.messages[1].text.contains("(src/lib.rs:3)"), "it moved: {}", lesson.messages[1].text);
    assert!(lesson.messages[1].text.contains("src/lib.rs:2\""), "also in the diagram: {}", lesson.messages[1].text);
    assert!(app.tutor.outdated_lessons().is_empty());

    app.write("src/lib.rs", &format!("// New\n{}", code.replace("a + b", "a - b")));
    let since = app.tutor.conversation("lesson").since.unwrap();
    assert!(since.changed.contains(&"src/lib.rs:3".to_owned()), "{since:?}");
    assert_eq!(app.tutor.outdated_lessons().len(), 2, "lesson 2 is about the same function");
    app.restart().await;
    assert_eq!(app.tutor.conversation("lesson").since, Some(since), "also after the app was closed");

    app.say("lesson", "Next").await;
    app.settled().await;
    assert_eq!(app.tutor.outdated_lessons().len(), 2, "only the learner asks for another check");
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    let lesson = app.tutor.conversation("lesson");
    assert_eq!(lesson.since, Some(Since::default()));
    assert!(lesson.messages[1].text.contains("(src/lib.rs:3)"), "{}", lesson.messages[1].text);
    assert!(matches!(lesson.check, Some(FactCheck::Done { .. })));
    assert_eq!(app.tutor.outdated_lessons().len(), 1);
}

#[tokio::test]
async fn a_lesson_whose_check_failed_still_notices_changes() {
    let mut app = App::new("--no-check").await;
    app.start().await;
    app.settled().await;
    app.write("src/lib.rs", "// Rewritten\n");
    assert_eq!(app.tutor.outdated_lessons().len(), 2, "known although the first check failed");
}

#[tokio::test]
async fn a_failed_check_of_an_old_lesson_says_nothing_about_its_code() {
    let mut app = App::new("--wrong").await;
    app.start().await;
    app.settled().await;
    // As an earlier version of the app would have left it.
    app.tutor.close().await.unwrap();
    let file = fs::read_dir(app.state_folder()).unwrap().next().unwrap().unwrap().path();
    let mut saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    for talk in saved["talks"].as_array_mut().unwrap() {
        talk.as_object_mut().unwrap().remove("seen");
    }
    fs::write(&file, saved.to_string()).unwrap();
    app.options = "--no-check";
    app.reopen().await;
    assert_eq!(app.tutor.conversation("lesson").since, None);
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    let lesson = app.tutor.conversation("lesson");
    assert_eq!(lesson.since, None, "nobody knows whether the code had changed before");
    let Some(FactCheck::Done { corrections, problem: Some(_) }) = lesson.check else { panic!("{:?}", lesson.check) };
    assert_eq!(corrections.len(), 2, "the earlier check still counts");
    app.tutor.check_lesson("lesson").unwrap();
    app.settled().await;
    assert_eq!(app.tutor.conversation("lesson").since, Some(Since::default()));
}

#[tokio::test]
async fn a_course_that_moved_still_notices_changes() {
    let mut app = App::new("").await;
    app.start().await;
    app.settled().await;
    app.tutor.close().await.unwrap();
    let file = fs::read_dir(app.state_folder()).unwrap().next().unwrap().unwrap().path();
    // Agents write whole paths.
    let root = app.tutor.project().root().to_string_lossy().replace('\\', "/");
    let saved = fs::read_to_string(&file).unwrap().replace("](src/lib.rs", &format!("]({root}/src/lib.rs"));
    assert!(saved.contains(&root));
    fs::write(&file, saved).unwrap();
    fs::rename(app.path("shop"), app.path("market")).unwrap();
    library::library(&app).move_course(&app.path("shop"), &app.path("market")).await.unwrap();
    app.reopen_at("market").await;
    assert_eq!(app.tutor.conversation("lesson").since, Some(Since::default()));
    let code = fs::read_to_string(app.path("market/src/lib.rs")).unwrap();
    fs::write(app.path("market/src/lib.rs"), code.replace("a + b", "a - b")).unwrap();
    assert_eq!(app.tutor.outdated_lessons().len(), 2);
}

#[tokio::test]
async fn a_course_stays_in_its_language_until_it_is_written_again() {
    let (mut app, _) = App::studied("").await;
    app.tutor.use_language(Language::SimplifiedChinese);
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    assert!(app.answer("lesson").await.contains("What does add do?"));
    assert_eq!(app.tutor.overview().language, Language::English);
    assert!(!app.say("lesson", "echo").await.contains("Chinese"));

    app.tutor.rebuild_course().await.unwrap();
    let lesson = app.answer("lesson").await;
    assert!(lesson.starts_with("# Lesson 1: `add` 是做什么的？"), "{lesson}");
    app.settled().await;
    let titles = |app: &App| app.tutor.overview().course.into_iter().map(|lesson| lesson.title).collect::<Vec<_>>();
    assert_eq!(titles(&app), ["add 是做什么的？", "谁在用 add？"]);

    // The app may speak English again, but not this course.
    app.restart().await;
    app.tutor.use_language(Language::English);
    assert_eq!(app.tutor.overview().language, Language::SimplifiedChinese);
    assert!(app.say("lesson", "echo").await.contains("in Simplified Chinese"));
}

#[tokio::test]
async fn a_course_can_be_in_traditional_chinese() {
    let mut app = App::new("").await;
    app.tutor.use_language(Language::TraditionalChinese);
    app.start().await;
    app.restart().await;
    assert_eq!(app.tutor.overview().language, Language::TraditionalChinese);
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("in Traditional Chinese") && !told.contains("Simplified"), "{told}");
}

#[tokio::test]
async fn a_course_that_cannot_be_written_again_keeps_its_language() {
    let (mut app, _) = App::studied("").await;
    app.tutor.use_language(Language::SimplifiedChinese);
    app.tutor.rebuild_course().await.unwrap();
    assert_eq!(app.tutor.overview().language, Language::SimplifiedChinese);
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;
    assert_eq!(app.tutor.overview().language, Language::English);
}

/// Version 0.2.0 wrote what the app said into the text, and knew no languages.
#[tokio::test]
async fn a_course_from_before_the_languages_opens() {
    let (mut app, second) = App::studied("").await;
    app.tutor.say("lesson", "wait").await.unwrap();
    app.until("the start of an answer", |tutor| {
        tutor.conversation("lesson").live.is_some_and(|live| !live.text.is_empty())
    })
    .await;
    app.tutor.stop("lesson").unwrap();
    app.answer("lesson").await;
    app.tutor.close().await.unwrap();

    let saved = fs::read_dir(app.state_folder()).unwrap().map(|entry| entry.unwrap().path());
    let file = saved.into_iter().find(|path| path.to_string_lossy().ends_with(".v2.json")).unwrap();
    let mut course: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    course.as_object_mut().unwrap().remove("language").unwrap();
    for talk in course["talks"].as_array_mut().unwrap() {
        for message in talk["messages"].as_array_mut().unwrap() {
            let Some(note) = message.as_object_mut().unwrap().remove("note") else { continue };
            if note["type"] == "stopped" {
                message["text"] = format!("{}\n\n*Stopped.*", message["text"].as_str().unwrap()).into();
            }
        }
    }
    fs::write(&file, course.to_string()).unwrap();

    app.reopen().await;
    let overview = app.tutor.overview();
    assert_eq!(overview.language, Language::English);
    assert_eq!(overview.course.len(), 2);
    assert_eq!(app.tutor.conversation("lesson").messages.last().unwrap().text, "Thinking about it\n\n*Stopped.*");
    assert_eq!(app.tutor.conversation(&overview.threads[0].id).messages[0].text, "Summarize these lines");
    assert_eq!(app.tutor.conversation(&second).messages.len(), 2);
}

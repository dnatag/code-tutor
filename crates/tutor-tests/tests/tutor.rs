//! Runs a tutor against a real agent process, the way the app does.

#[cfg(test)]
mod app;

use std::fs;

use tutor_core::{Error, Speaker, Tutor};

use crate::app::App;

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

#[tokio::test]
async fn an_agent_hears_the_instructions_once_and_the_background_when_it_changes() {
    let mut app = App::new("").await;
    app.tutor.use_background("Python").await.unwrap();
    app.start().await;
    assert_eq!(app.say("lesson", "echo").await, "echo");

    app.tutor.use_background("Haskell").await.unwrap();
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("changed their background") && told.contains("Haskell"), "{told}");
    assert_eq!(app.say("lesson", "echo").await, "echo");
}

#[tokio::test]
async fn a_new_session_gets_the_instructions_and_the_transcript() {
    let mut app = App::new("").await;
    app.tutor.use_background("Python").await.unwrap();
    app.start().await;
    app.restart().await;
    assert_eq!(app.tutor.overview().background, "Python");
    let told = app.say("lesson", "echo").await;
    for part in
        ["# Code tutor", "already read for you: Python", "LEARNER:\nTeach me this project.", "TUTOR:\n# Lesson 1"]
    {
        assert!(told.contains(part), "{part} is missing");
    }
}

#[tokio::test]
async fn a_question_about_lines_is_its_own_conversation() {
    for options in ["", "--fork"] {
        let mut app = App::new(options).await;
        app.start().await;
        let thread = app.tutor.explain("src/lib.rs", 2, 99, "", Some("lesson")).await.unwrap();
        assert_eq!((thread.lines.start, thread.lines.end), (2, 3));
        assert_eq!(thread.lines.quote, "    a + b\n}");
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
async fn an_answer_can_be_stopped() {
    let mut app = App::new("").await;
    app.start().await;
    app.tutor.say("lesson", "wait").await.unwrap();
    let writing = |tutor: &Tutor| tutor.conversation("lesson").live.is_some_and(|live| !live.text.is_empty());
    app.until("some text", writing).await;
    assert!(matches!(app.tutor.say("lesson", "Hello?").await, Err(Error::StillAnswering)));
    assert!(matches!(app.tutor.use_model("large").await, Err(Error::AgentBusy)));
    app.tutor.stop("lesson").unwrap();
    assert_eq!(app.answer("lesson").await, "Thinking about it\n\n*Stopped.*");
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

#[tokio::test]
async fn an_agent_that_needs_a_sign_in_says_so() {
    let mut app = App::new("--sign-in").await;
    let problem = app.start().await;
    assert!(problem.contains("scripted-agent needs you to sign in"), "{problem}");
}

#[tokio::test]
async fn the_chosen_model_is_used_now_and_after_a_restart() {
    let mut app = App::new("").await;
    app.start().await;
    let models = app.tutor.models().await.unwrap();
    assert_eq!(models.current.as_deref(), Some("small"));
    assert_eq!(models.choices.len(), 2);
    app.tutor.use_model("large").await.unwrap();
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model.");
    app.restart().await;
    assert_eq!(app.tutor.overview().model.as_deref(), Some("large"));
    assert_eq!(app.say("lesson", "Next").await, "Answered with the large model.");
    assert!(matches!(app.tutor.use_agent("none").await, Err(Error::UnknownAgent)));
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

#[tokio::test]
async fn a_course_goes_from_lesson_to_lesson() {
    let mut app = App::new("").await;
    let titles = |app: &App| app.tutor.overview().course.into_iter().map(|lesson| lesson.title).collect::<Vec<_>>();
    let first = app.start().await;
    assert!(!first.contains("course"), "the block with the course is taken out: {first}");
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?"]);

    let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
    assert!(app.answer(&second).await.starts_with("# Lesson 2: Who calls add?"));
    let course = app.tutor.overview().course;
    assert!(course[0].done && course[1].started && !course[1].done);
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2, "every lesson has its own conversation");
    app.tutor.start_lesson(&second).await.unwrap();
    assert_eq!(app.tutor.conversation(&second).messages.len(), 2, "a lesson starts once");

    app.say(&second, "add a lesson").await;
    assert_eq!(titles(&app), ["What does add do?", "Who calls add?", "What is missing?"]);
    app.restart().await;
    let course = app.tutor.overview().course;
    assert!(course[0].done && course[1].started && !course[2].started);
    assert!(matches!(app.tutor.remove(&second).await, Err(Error::LessonIsPermanent)));
    assert!(matches!(app.tutor.start_lesson("none").await, Err(Error::NoLesson)));

    app.tutor.start_lesson(&course[2].id).await.unwrap();
    app.answer(&course[2].id).await;
    assert_eq!(app.tutor.finish_lesson(&course[2].id).await.unwrap(), None, "that was the last one");
}

#[tokio::test]
async fn a_lesson_hears_about_the_others_and_about_a_changed_course() {
    let mut app = App::new("").await;
    app.start().await;
    let second = app.tutor.finish_lesson("lesson").await.unwrap().unwrap();
    app.answer(&second).await;
    app.say(&second, "add a lesson").await;
    assert_eq!(app.say(&second, "echo").await, "echo", "it made the change itself");
    let told = app.say("lesson", "echo").await;
    assert!(told.contains("1. What does add do? (finished)\n2. Who calls add?\n3. What is missing?"), "{told}");
    assert_eq!(app.say("lesson", "echo").await, "echo");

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
    assert!(!app.tutor.overview().course[0].done);
}

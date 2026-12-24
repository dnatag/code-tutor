//! The list of courses, with real ones behind it.

use std::fs;
use std::path::Path;

use tutor_core::{Error, Library, Store};

use crate::app::App;

fn library(app: &App) -> Library {
    Library::new(Store::new(app.state_folder()), app.path("notes"))
}

#[tokio::test]
async fn lists_how_far_a_course_is() {
    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let courses = library(&app).courses().await.unwrap();
    let [course] = courses.as_slice() else { panic!("{courses:?}") };
    assert_eq!((course.name.as_str(), course.missing, course.reading), ("shop", false, Some(1)));
    assert_eq!(Path::new(&course.root), app.path("shop"));
    let lessons: Vec<_> = course.lessons.iter().map(|lesson| (lesson.title.as_str(), lesson.done)).collect();
    assert_eq!(lessons, [("What does add do?", true), ("Who calls add?", false)]);
}

#[tokio::test]
async fn a_removed_course_can_come_back_until_it_is_forgotten() {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let (library, root) = (library(&app), app.path("shop"));
    let notes = app.path("notes/shop.md");
    fs::write(&notes, format!("{}\n\nStopped at lesson 2\n", root.display())).unwrap();

    library.remove(&root).await.unwrap();
    assert!(library.courses().await.unwrap().is_empty());
    library.forget_removed().await.unwrap(); // As the app does before it opens a project.
    library.bring_back().await.unwrap();
    assert!(library.courses().await.unwrap().is_empty());

    app.reopen().await;
    assert!(app.tutor.overview().course.is_empty(), "it starts afresh");
    assert_eq!(fs::read_to_string(&notes).unwrap(), format!("{}\n", root.display()));
    assert!(app.path("shop/src/lib.rs").exists());
}

#[tokio::test]
async fn undo_brings_back_everything() {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let library = library(&app);
    let before = library.courses().await.unwrap();
    library.remove(&app.path("shop")).await.unwrap();
    library.bring_back().await.unwrap();
    assert_eq!(library.courses().await.unwrap(), before);
    app.reopen().await;
    assert_eq!(app.tutor.overview().threads.len(), 1);
}

#[tokio::test]
async fn a_course_follows_a_project_that_moved() {
    let (mut app, _) = App::studied("").await;
    let from = app.path("shop");
    app.tutor.close().await.unwrap();
    fs::write(app.path("notes/shop.md"), format!("# {}\n\nSee {}/src/lib.rs\n", from.display(), from.display()))
        .unwrap();
    let to = app.path("market");
    fs::rename(&from, &to).unwrap();
    let library = library(&app);
    assert!(library.courses().await.unwrap()[0].missing);
    assert!(matches!(library.move_course(&from, &app.path("nowhere")).await, Err(Error::NoFolder(_))));

    library.move_course(&from, &to).await.unwrap();
    let course = library.courses().await.unwrap().remove(0);
    assert_eq!((course.name.as_str(), course.missing), ("market", false));
    let notes = fs::read_to_string(app.path("notes/market.md")).unwrap();
    assert_eq!(notes, format!("{}\n\nSee {}/src/lib.rs\n", to.display(), to.display()));

    app.reopen_at("market").await;
    // The agent has a new session for the new folder, with what was said before.
    assert_eq!(app.say("lesson", "And now?").await, "Answered with the small model.");
}

#[tokio::test]
async fn a_course_does_not_move_onto_another() {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    fs::create_dir(app.path("market")).unwrap();
    app.reopen_at("market").await;
    app.start().await;
    app.tutor.close().await.unwrap();
    let moved = library(&app).move_course(&app.path("shop"), &app.path("market")).await;
    assert!(matches!(moved, Err(Error::HasCourse(name)) if name == "market"));
}

#[tokio::test]
async fn knows_the_background_without_a_project() {
    let app = App::new("").await;
    app.tutor.use_background("Python").await.unwrap();
    app.tutor.close().await.unwrap();
    let library = library(&app);
    assert_eq!(library.background().await.unwrap(), "Python");
    assert_eq!(library.use_background(" Python,  SQL ").await.unwrap(), "Python, SQL");
}

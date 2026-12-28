//! The list of courses, with real ones behind it.

use std::fs;
use std::path::Path;

use tutor_core::{Aim, Error, Leftover, Library, Profile, Store};

use crate::app::App;

pub fn library(app: &App) -> Library {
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
    library.forget_removed().await.unwrap(); // As the app does when it has opened a project.
    assert!(matches!(library.bring_back(&root).await, Err(Error::NoCourse(_))));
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
    library.bring_back(&app.path("shop")).await.unwrap();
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
    let link = to.to_string_lossy().replace('\\', "/");
    assert_eq!(notes, format!("{}\n\nSee {link}/src/lib.rs\n", to.display()));
    let old = fs::read_to_string(app.path("notes/shop.md")).unwrap();
    assert_eq!(old, format!("{}\n", from.display()), "a new project there starts without them");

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

/// Two courses, `shop` and `market`, with notes about each.
async fn two_courses() -> App {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    fs::create_dir(app.path("market")).unwrap();
    app.reopen_at("market").await;
    app.start().await;
    app.tutor.close().await.unwrap();
    for name in ["shop", "market"] {
        let text = format!("{}\nAbout the {name}\n", app.path(name).display());
        fs::write(app.path(&format!("notes/{name}.md")), text).unwrap();
    }
    app
}

#[tokio::test]
async fn removing_a_second_course_keeps_the_first_one_safe() {
    let app = two_courses().await;
    let library = library(&app);
    library.remove(&app.path("shop")).await.unwrap();
    library.remove(&app.path("market")).await.unwrap();
    library.bring_back(&app.path("shop")).await.unwrap();
    library.forget_removed().await.unwrap();
    let names: Vec<_> = library.courses().await.unwrap().into_iter().map(|course| course.name).collect();
    assert_eq!(names, ["shop"]);
    assert!(fs::read_to_string(app.path("notes/shop.md")).unwrap().contains("About the shop"));
    assert!(!fs::read_to_string(app.path("notes/market.md")).unwrap().contains("About"));
}

#[tokio::test]
async fn a_course_keeps_its_notes_where_another_was_removed() {
    let app = two_courses().await;
    let library = library(&app);
    library.remove(&app.path("market")).await.unwrap();
    library.move_course(&app.path("shop"), &app.path("market")).await.unwrap();
    library.forget_removed().await.unwrap();
    let notes = fs::read_to_string(app.path("notes/market.md")).unwrap();
    assert_eq!(notes, format!("{}\nAbout the shop\n", app.path("market").display()));
}

#[tokio::test]
async fn a_new_course_keeps_its_notes_when_the_removed_one_is_forgotten_late() {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let library = library(&app);
    library.remove(&app.path("shop")).await.unwrap();
    app.reopen().await;
    app.start().await;
    app.tutor.close().await.unwrap();
    let text = format!("{}\nAbout the new course\n", app.path("shop").display());
    fs::write(app.path("notes/shop.md"), &text).unwrap();
    library.forget_removed().await.unwrap();
    assert_eq!(fs::read_to_string(app.path("notes/shop.md")).unwrap(), text);
}

#[tokio::test]
async fn a_broken_file_does_not_hide_the_other_courses() {
    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    fs::write(app.path("state/broken-1.v2.json"), "{").unwrap();
    assert_eq!(library(&app).courses().await.unwrap().len(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn a_course_that_cannot_be_moved_keeps_its_notes() {
    use std::os::unix::fs::PermissionsExt;

    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    fs::create_dir(app.path("market")).unwrap();
    let text = format!("{}\nAbout the shop\n", app.path("shop").display());
    fs::write(app.path("notes/shop.md"), &text).unwrap();
    let allow = |mode| fs::set_permissions(app.state_folder(), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o500);
    let moved = library(&app).move_course(&app.path("shop"), &app.path("market")).await;
    allow(0o700);
    moved.unwrap_err();
    assert_eq!(fs::read_to_string(app.path("notes/shop.md")).unwrap(), text);
}

#[tokio::test]
async fn notes_that_are_already_there_stay_when_a_course_moves_there() {
    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let (from, to) = (app.path("shop"), app.path("market"));
    fs::create_dir(&to).unwrap();
    fs::write(app.path("notes/shop.md"), format!("{}\nAbout the shop\n", from.display())).unwrap();
    fs::write(app.path("notes/market.md"), format!("{}\nAbout the market\n", to.display())).unwrap();
    library(&app).move_course(&from, &to).await.unwrap();
    let notes = fs::read_to_string(app.path("notes/market.md")).unwrap();
    assert_eq!(notes, format!("{}\nAbout the market\nAbout the shop\n", to.display()));
}

#[tokio::test]
async fn knows_the_background_without_a_project() {
    let app = App::new("").await;
    app.tutor.use_profile(&Profile::parse("Python")).await.unwrap();
    app.tutor.close().await.unwrap();
    let library = library(&app);
    assert_eq!(library.profile().await.unwrap().about, "Python");
    assert_eq!(library.use_profile(&Profile::parse(" Python,  SQL ")).await.unwrap().about, "Python, SQL");
}

#[tokio::test]
async fn what_an_older_version_left_out_moves_with_its_course() {
    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    for file in fs::read_dir(app.state_folder()).unwrap() {
        let path = file.unwrap().path();
        let mut saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let fields = saved.as_object_mut().unwrap();
        fields.remove("offers");
        fields.remove("planned");
        fields.insert("left_out".to_owned(), serde_json::json!(["The README. It is short."]));
        fs::write(path, saved.to_string()).unwrap();
    }
    fs::rename(app.path("shop"), app.path("market")).unwrap();
    library(&app).move_course(&app.path("shop"), &app.path("market")).await.unwrap();
    let mut app = app;
    app.reopen_at("market").await;
    let overview = app.tutor.overview();
    assert_eq!((overview.offers[0].title.as_str(), overview.planned), ("The README", true));
}

#[tokio::test]
async fn sessions_go_on_only_while_the_notes_stay_in_their_folder() {
    let (mut app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let file = fs::read_dir(app.state_folder()).unwrap().next().unwrap().unwrap().path();
    let read = || serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&file).unwrap()).unwrap();
    let has_session = |saved: &serde_json::Value| saved["talks"][0].get("session").is_some();
    app.reopen().await;
    app.tutor.use_aim(Aim::default()).await.unwrap();
    app.tutor.close().await.unwrap();
    let mut saved = read();
    assert!(has_session(&saved));

    saved.as_object_mut().unwrap().remove("notes"); // As version 0.6.0 saved it.
    fs::write(&file, saved.to_string()).unwrap();
    app.reopen().await;
    app.tutor.use_aim(Aim::default()).await.unwrap();
    app.tutor.close().await.unwrap();
    assert!(!has_session(&read()));
}

/// Every file in the state folder, with what is in it.
fn state_of(app: &App) -> Vec<(String, Vec<u8>)> {
    let files = fs::read_dir(app.state_folder()).unwrap().map(|file| file.unwrap().path());
    let mut files: Vec<_> =
        files.map(|path| (path.file_name().unwrap().display().to_string(), fs::read(&path).unwrap())).collect();
    files.sort();
    files
}

/// Adds a second course for the same project, with only these messages in lesson 1.
fn second_course(app: &App, messages: serde_json::Value) {
    let mut course: serde_json::Value = serde_json::from_slice(&state_of(app)[0].1).unwrap();
    course["talks"] = serde_json::json!([{ "id": "lesson", "messages": messages }]);
    fs::write(app.state_folder().join("shop-0.v2.json"), course.to_string()).unwrap();
}

#[tokio::test]
async fn a_second_course_does_not_take_the_place_of_the_real_one() {
    let failed = serde_json::json!({ "from": "tutor", "text": "", "note": { "type": "stopped" } });
    let asked = serde_json::json!({ "from": "you", "text": "Teach me" });
    for messages in [serde_json::json!([]), serde_json::json!([asked]), serde_json::json!([asked, failed])] {
        let (mut app, _) = App::studied("").await;
        app.tutor.close().await.unwrap();
        let library = library(&app);
        let before = state_of(&app);
        assert!(library.settle().await.is_empty());
        assert_eq!(state_of(&app), before, "one course for each project is left alone");

        second_course(&app, messages); // As version 0.6.0 made it when it found no course after the move.
        let aside = app.state_folder().join("shop-0.v2.json.older-2");
        for _ in 0..2 {
            assert_eq!(library.settle().await, [Leftover::Unused(aside.display().to_string())]);
        }
        app.reopen().await;
        assert_eq!(app.tutor.overview().threads.len(), 1, "the real course is open");
        app.tutor.close().await.unwrap();

        library.remove(&app.path("shop")).await.unwrap();
        library.forget_removed().await.unwrap();
        assert!(aside.exists(), "what was set aside is never deleted");
    }
}

#[tokio::test]
async fn of_two_courses_with_as_many_answers_the_one_used_last_stays() {
    let (app, _) = App::studied("").await;
    app.tutor.close().await.unwrap();
    let [(name, bytes)] = &state_of(&app)[..] else { panic!("one course") };
    let older = app.state_folder().join("shop-0.v2.json");
    fs::write(&older, bytes).unwrap();
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    fs::File::options().write(true).open(&older).unwrap().set_modified(then).unwrap();
    library(&app).settle().await;
    let names: Vec<_> = state_of(&app).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["shop-0.v2.json.older-2", name.as_str()]);
}

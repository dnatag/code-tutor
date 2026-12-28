//! Lessons about changes, with real repositories.

use std::fs;
use std::path::Path;
use std::process::Command;

use tutor_core::{Changes, Error, FileChange, Lines, Question, Reading, Reason, Source, Tutor};

use crate::app::App;

const NEW: &str = "fn add(a: u8, b: u8) -> u8 {\n    a.saturating_add(b)\n}\n";

fn git(folder: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    for name in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{name}_NAME"), "Test").env(format!("GIT_{name}_EMAIL"), "test@example.com");
    }
    let config = if cfg!(windows) { "NUL" } else { "/dev/null" };
    command.env("GIT_CONFIG_GLOBAL", config).env("GIT_CONFIG_NOSYSTEM", "1");
    let output = command.arg("-C").arg(folder).args(arguments).output().unwrap();
    assert!(output.status.success(), "{arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn commit(folder: &Path, message: &str) {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", message]);
}

/// The project `shop`, with one commit on `main`.
async fn repository(options: &'static str) -> App {
    let app = App::new(options).await;
    let shop = app.path("shop");
    app.write("old.rs", "fn unused() {}\n");
    app.write(".gitignore", "ignored\n");
    git(&shop, &["init", "--quiet", "--initial-branch=main"]);
    commit(&shop, "Start");
    app
}

fn folder(app: &App, name: &str) -> Source {
    Source::Folder { path: app.path(name).to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR) }
}

/// The source as the list has it, because Git writes paths in its own way.
async fn found(app: &App, name: &str) -> Source {
    let list = app.changes().list(&app.path("shop")).await.unwrap();
    list.found.into_iter().find(|change| change.name == name).expect(name).source
}

#[tokio::test]
async fn finds_unfinished_work_in_worktrees_and_branches() {
    let app = repository("").await;
    let shop = app.path("shop");
    assert!(app.changes().list(&shop).await.unwrap().found.is_empty());

    git(&shop, &["worktree", "add", "--quiet", "-b", "feature", "../side"]);
    fs::write(app.path("side/src/lib.rs"), NEW).unwrap();
    commit(&app.path("side"), "Saturate");
    fs::write(app.path("side/new.rs"), "").unwrap();
    git(&shop, &["worktree", "add", "--quiet", "--detach", "../review", "feature"]);
    git(&shop, &["branch", "waiting", "feature"]);
    git(&shop, &["branch", "merged"]);
    app.write("ignored", "x");
    app.write("draft.rs", "x");

    let list = app.changes().list(&shop).await.unwrap();
    let seen: Vec<_> = list
        .found
        .iter()
        .map(|change| (change.name.as_str(), change.base.as_deref(), change.commits, change.uncommitted_files))
        .collect();
    assert_eq!(seen[0], ("main", None, 0, 1), "the open folder comes first, without the ignored file");
    assert!(seen.contains(&("feature", Some("main"), 1, 1)), "{seen:?}");
    assert!(seen.contains(&("waiting", Some("main"), 1, 0)), "{seen:?}");
    assert_eq!(seen.len(), 3, "the same commit is there once, and nothing that is merged: {seen:?}");
    assert!(list.found[0].here && !list.found[1].here);
    assert!(list.bases.contains(&"waiting".to_owned()));
}

#[tokio::test]
async fn work_that_began_on_develop_is_compared_with_develop() {
    let app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "--create", "develop"]);
    app.write("a.rs", "a\n");
    commit(&shop, "On develop");
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    app.write("b.rs", "b\n");
    commit(&shop, "On the feature");

    let source = found(&app, "feature").await;
    let id = app.changes().freeze(&shop, &source, None).await.unwrap();
    let mut app = app;
    app.open_change(&id).await;
    let change = app.tutor.overview().change.unwrap();
    assert_eq!((change.base.as_deref(), change.commits, change.files.len()), (Some("develop"), 1, 1));

    let id = app.changes().freeze(&shop, &source, Some("main")).await.unwrap();
    app.open_change(&id).await;
    let change = app.tutor.overview().change.unwrap();
    assert_eq!((change.base.as_deref(), change.commits, change.files.len()), (Some("main"), 2, 2));
}

#[tokio::test]
async fn an_agent_that_reads_a_diff_is_shown_with_the_file() {
    let mut app = repository("").await;
    app.write("src/lib.rs", NEW);
    git(&app.path("shop"), &["mv", "old.rs", "moved.rs"]);
    let id = app.changes().freeze(&app.path("shop"), &folder(&app, "shop"), None).await.unwrap();
    app.open_change(&id).await;
    app.start().await;
    for (asked, path, line) in
        [("read the diff", "src/lib.rs", 1), ("read the old one", "moved.rs", 1), ("read on", "src/lib.rs", 2)]
    {
        app.tutor.say("lesson", asked).await.unwrap();
        let reading = |tutor: &Tutor| tutor.conversation("lesson").live.and_then(|live| live.reading);
        app.until("the name of the file", |tutor| reading(tutor).is_some()).await;
        assert_eq!(reading(&app.tutor), Some(Reading { path: path.into(), line }), "{asked}");
        app.tutor.read(path).await.unwrap();
        app.tutor.stop("lesson").unwrap();
        app.answer("lesson").await;
    }
}

#[tokio::test]
async fn merging_main_does_not_change_where_the_work_began() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "--create", "develop"]);
    app.write("a.rs", "a\n");
    commit(&shop, "On develop");
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    app.write("b.rs", "b\n");
    commit(&shop, "On the feature");
    git(&shop, &["switch", "--quiet", "main"]);
    app.write("c.rs", "c\n");
    commit(&shop, "On main");
    git(&shop, &["switch", "--quiet", "feature"]);
    git(&shop, &["merge", "--quiet", "--no-edit", "main"]);

    let id = app.changes().freeze(&shop, &found(&app, "feature").await, None).await.unwrap();
    app.open_change(&id).await;
    assert_eq!(app.tutor.overview().change.unwrap().base.as_deref(), Some("develop"));
}

#[tokio::test]
async fn a_branch_without_a_shared_commit_does_not_hide_the_others() {
    let app = repository("").await;
    let shop = app.path("shop");
    let tree = git(&shop, &["write-tree"]);
    let pages = git(&shop, &["commit-tree", tree.trim(), "-m", "Pages"]);
    git(&shop, &["branch", "gh-pages", pages.trim()]);
    app.write("draft.rs", "x");
    let list = app.changes().list(&shop).await.unwrap();
    assert_eq!(list.found.iter().map(|change| change.name.as_str()).collect::<Vec<_>>(), ["main"]);
    let error = app.changes().freeze(&shop, &list.found[0].source, Some("gh-pages")).await.unwrap_err();
    assert!(error.to_string().contains("no commit in common"), "{error}");
}

#[tokio::test]
async fn only_the_file_that_a_lesson_links_to_is_in_it() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    fs::create_dir_all(shop.join("inner/src")).unwrap();
    app.write("lib.rs", NEW);
    app.write("inner/src/lib.rs", NEW);
    app.write("src/lib.rs", NEW);
    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    app.start().await;
    let files = app.tutor.overview().change.unwrap().files;
    let linked: Vec<_> = files.iter().filter(|file| file.in_lesson).map(|file| file.path.as_str()).collect();
    assert_eq!(linked, ["src/lib.rs"]);

    app.settled().await;
    app.say("lesson", "echo").await;
    app.tutor.rebuild_lesson("lesson").await.unwrap();
    assert!(app.answer("lesson").await.starts_with("# What happens to a large sum?"));
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2);
}

#[cfg(unix)]
#[tokio::test]
async fn links_that_lead_out_together_are_left_out() {
    use std::os::unix::fs::symlink;
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    // Each link looks harmless by itself. From the copy, in `state/changes/<id>/copy/shop`, they lead to the secret.
    fs::write(app.path("secret.txt"), "secret").unwrap();
    let deep = shop.join("a/b/c/d/e/f");
    fs::create_dir_all(&deep).unwrap();
    symlink("../../../../../..", deep.join("root")).unwrap();
    symlink("root/../../../../../secret.txt", deep.join("leak")).unwrap();
    symlink("round", shop.join("round")).unwrap();
    for folder in ["folder", "committed"] {
        if folder == "committed" {
            commit(&shop, "Links");
            git(&shop, &["switch", "--quiet", "main"]);
        }
        let id = app.changes().freeze(&shop, &found(&app, "feature").await, None).await.unwrap();
        app.open_change(&id).await;
        let left_out = app.tutor.overview().change.unwrap().left_out;
        let paths: Vec<_> = left_out.iter().map(|file| file.path.as_str()).collect();
        assert!(paths.contains(&"round") && paths.contains(&"a/b/c/d/e/f/leak"), "{folder}: {paths:?}");
        assert!(app.tutor.read("a/b/c/d/e/f/leak").await.is_err(), "{folder}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_folder_that_became_a_link_is_a_link() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    fs::rename(shop.join("src"), shop.join("moved")).unwrap();
    std::os::unix::fs::symlink("moved", shop.join("src")).unwrap();
    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    let files = app.tutor.overview().change.unwrap().files;
    let removed = files.iter().find(|file| file.path == "src/lib.rs").unwrap();
    assert_eq!(removed.change, FileChange::Removed);
}

#[tokio::test]
async fn a_removed_lock_file_can_still_be_read() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    app.write("Cargo.lock", "x\n");
    commit(&shop, "Lock");
    fs::rename(shop.join("Cargo.lock"), app.path("elsewhere")).unwrap();
    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    let file = app.tutor.read("Cargo.lock").await.unwrap();
    assert_eq!((file.path.as_str(), file.lines), ("Cargo.lock", vec!["x".to_owned()]));
}

#[tokio::test]
async fn a_branch_leaves_out_the_same_files_as_a_folder() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    fs::create_dir(shop.join(".code-tutor")).unwrap();
    app.write(".code-tutor/summary.md", "Not ours\n");
    fs::write(shop.join("big.bin"), vec![b'x'; 21 << 20]).unwrap();
    app.write("src/lib.rs", NEW);
    commit(&shop, "Everything");
    let head = git(&shop, &["rev-parse", "HEAD"]);
    git(&shop, &["update-index", "--add", "--cacheinfo", &format!("160000,{},nested", head.trim())]);
    git(&shop, &["commit", "--quiet", "--message", "Another repository"]);
    git(&shop, &["switch", "--quiet", "main"]);

    let id = app.changes().freeze(&shop, &found(&app, "feature").await, None).await.unwrap();
    app.open_change(&id).await;
    let change = app.tutor.overview().change.unwrap();
    let left_out: Vec<_> = change.left_out.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(left_out, [".code-tutor/summary.md", "big.bin", "nested"]);
    assert_eq!(change.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["src/lib.rs"]);
}

#[tokio::test]
async fn a_frozen_change_has_everything_and_never_moves() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    app.write("src/lib.rs", NEW);
    app.write("fresh.rs", "fn fresh() {}\n");
    app.write("Cargo.lock", "x\n");
    app.write(".env", "PASSWORD=1");
    app.write("staged.pem", "PASSWORD=2");
    git(&shop, &["add", "staged.pem"]);
    fs::remove_file(shop.join("old.rs")).unwrap();
    let before = git(&shop, &["status", "--porcelain"]);
    let index = fs::read(shop.join(".git/index")).unwrap();

    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    assert_eq!(git(&shop, &["status", "--porcelain"]), before);
    assert_eq!(fs::read(shop.join(".git/index")).unwrap(), index, "nothing is written to the repository");
    app.write("src/lib.rs", "// Changed again.\n");
    app.open_change(&id).await;

    let change = app.tutor.overview().change.unwrap();
    let files: Vec<_> = change.files.iter().map(|file| (file.path.as_str(), file.change)).collect();
    let expected = [
        ("Cargo.lock", FileChange::Added),
        ("fresh.rs", FileChange::Added),
        ("old.rs", FileChange::Removed),
        ("src/lib.rs", FileChange::Changed),
    ];
    assert_eq!(files, expected);
    assert_eq!(change.files[0].set_aside, Some(Reason::LockFile));
    assert_eq!((change.files[3].added_lines, change.files[3].removed_lines), (1, 1));
    let left_out: Vec<_> = change.left_out.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(left_out, ["staged.pem", ".env"], "a secret that isn't committed yet");
    assert!(app.tutor.read(".env").await.is_err());

    let file = app.tutor.read("src/lib.rs").await.unwrap();
    assert_eq!(file.lines[1..3], ["    a + b", "    a.saturating_add(b)"]);
    let numbers = file.numbers.unwrap();
    assert_eq!((numbers[1].old, numbers[1].new, numbers[2].new), (Some(2), None, Some(2)));
    assert_eq!(app.tutor.read("old.rs").await.unwrap().lines, ["fn unused() {}"]);
    assert!(app.tutor.read(".gitignore").await.unwrap().numbers.is_none());
    let files = app.tutor.files().await;
    assert!(
        files.contains(&"old.rs".to_owned()) && !files.iter().any(|file| file.contains(".code-tutor")),
        "{files:?}"
    );
}

#[tokio::test]
async fn other_line_endings_are_not_a_change() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["config", "core.autocrlf", "false"]);
    app.write("src/lib.rs", &NEW.replace('\n', "\r\n"));
    app.write("old.rs", "fn unused() {}\r\n");
    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    let files = app.tutor.overview().change.unwrap().files;
    assert_eq!(files[0].set_aside, Some(Reason::LineEndings));
    assert_eq!((files[1].added_lines, files[1].removed_lines), (1, 1));
    let file = app.tutor.read("src/lib.rs").await.unwrap();
    assert_eq!(file.lines[1..3], ["    a + b", "    a.saturating_add(b)"]);
}

#[tokio::test]
async fn notices_when_the_original_moves_on() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    app.write("src/lib.rs", NEW);
    let source = found(&app, "main").await;
    let id = app.changes().freeze(&shop, &source, None).await.unwrap();
    assert_eq!(app.changes().freeze(&shop, &source, None).await.unwrap(), id, "the same state isn't copied twice");
    app.open_change(&id).await;
    assert!(app.changes().is_current(app.tutor.project()).await.unwrap());

    app.write("src/lib.rs", "// Changed again.\n");
    assert!(!app.changes().is_current(app.tutor.project()).await.unwrap());
    assert_ne!(app.changes().freeze(&shop, &source, None).await.unwrap(), id);
}

#[tokio::test]
async fn finds_branches_in_a_repository_without_a_checkout() {
    let app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "-c", "rounding"]);
    app.write("src/lib.rs", NEW);
    commit(&shop, "Round");
    git(&shop, &["clone", "--quiet", "--bare", ".", "../bare.git"]);
    let list = app.changes().list(&app.path("bare.git")).await.unwrap();
    assert_eq!(list.found.iter().map(|change| change.name.as_str()).collect::<Vec<_>>(), ["rounding"]);
}

#[tokio::test]
async fn a_broken_lesson_does_not_hide_the_others() {
    let (app, _) = lesson("").await;
    let broken = app.path("state/changes/broken");
    fs::create_dir(&broken).unwrap();
    fs::write(broken.join("change.json"), "{").unwrap();
    assert_eq!(app.changes().list(&app.path("shop")).await.unwrap().lessons.len(), 1);
}

#[tokio::test]
async fn an_original_that_is_gone_is_not_as_it_was() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "-c", "rounding"]);
    app.write("src/lib.rs", NEW);
    commit(&shop, "Round");
    git(&shop, &["switch", "main"]);
    let id = app.changes().freeze(&shop, &Source::Branch { name: "rounding".into() }, None).await.unwrap();
    app.open_change(&id).await;
    assert!(app.changes().is_current(app.tutor.project()).await.unwrap());
    git(&shop, &["branch", "-D", "rounding"]);
    assert!(!app.changes().is_current(app.tutor.project()).await.unwrap());

    fs::write(shop.join(".git/HEAD"), "broken").unwrap();
    app.changes().is_current(app.tutor.project()).await.unwrap_err();
    fs::remove_dir_all(&shop).unwrap();
    assert!(!app.changes().is_current(app.tutor.project()).await.unwrap());
}

#[tokio::test]
async fn a_change_can_be_taught_from_a_subfolder() {
    let mut app = repository("").await;
    let (shop, inner) = (app.path("shop"), app.path("shop/src"));
    git(&shop, &["config", "diff.relative", "true"]);
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    app.write("src/lib.rs", NEW);
    fs::remove_file(shop.join("old.rs")).unwrap();
    for state in ["not committed", "committed", "not checked out"] {
        match state {
            "committed" => commit(&shop, "Saturate"),
            "not checked out" => drop(git(&shop, &["switch", "--quiet", "main"])),
            _ => {}
        }
        let list = app.changes().list(&inner).await.unwrap();
        let change = list.found.into_iter().find(|change| change.name == "feature").expect(state);
        let id = app.changes().freeze(&inner, &change.source, None).await.expect(state);
        app.open_change(&id).await;
        let files = app.tutor.overview().change.unwrap().files;
        let files: Vec<_> = files.iter().map(|file| (file.path.as_str(), file.change)).collect();
        assert_eq!(files, [("old.rs", FileChange::Removed), ("src/lib.rs", FileChange::Changed)], "{state}");
        let file = app.tutor.read("src/lib.rs").await.unwrap();
        assert_eq!(file.lines[1..3], ["    a + b", "    a.saturating_add(b)"], "{state}");
        assert_eq!(app.tutor.read("old.rs").await.unwrap().lines, ["fn unused() {}"], "{state}");
    }
}

#[tokio::test]
async fn a_branch_that_is_not_checked_out_can_be_taught() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    git(&shop, &["switch", "--quiet", "--create", "feature"]);
    app.write("src/lib.rs", NEW);
    git(&shop, &["mv", "old.rs", "moved.rs"]);
    commit(&shop, "Saturate");
    git(&shop, &["switch", "--quiet", "main"]);

    let id = app.changes().freeze(&shop, &found(&app, "feature").await, None).await.unwrap();
    app.open_change(&id).await;
    let change = app.tutor.overview().change.unwrap();
    assert_eq!(change.files[0].moved_from.as_deref(), Some("old.rs"));
    assert_eq!(change.files.len(), 2);
    let moved = app.tutor.read("moved.rs").await.unwrap();
    assert_eq!((moved.lines.len(), moved.numbers.unwrap()[0].old), (1, Some(1)));
}

#[cfg(unix)]
#[tokio::test]
async fn links_that_lead_out_are_left_out() {
    let mut app = repository("").await;
    let shop = app.path("shop");
    fs::write(app.path("secret.txt"), "secret").unwrap();
    std::os::unix::fs::symlink("../secret.txt", shop.join("out.txt")).unwrap();
    std::os::unix::fs::symlink("old.rs", shop.join("in.rs")).unwrap();
    let id = app.changes().freeze(&shop, &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    let left_out = app.tutor.overview().change.unwrap().left_out;
    assert_eq!(left_out.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["out.txt"]);
    assert_eq!(app.tutor.read("in.rs").await.unwrap().lines, ["fn unused() {}"]);
}

#[tokio::test]
async fn says_why_there_is_nothing_to_teach() {
    let app = App::new("").await;
    let shop = app.path("shop");
    assert!(matches!(app.changes().list(&shop).await, Err(Error::NotInGit)));
    git(&shop, &["init", "--quiet", "--initial-branch=main"]);
    commit(&shop, "Start");
    let changes = app.changes();
    let nothing = changes.freeze(&shop, &Source::Branch { name: "main".into() }, None).await;
    assert!(matches!(nothing, Err(Error::NothingChanged)), "{nothing:?}");
    let elsewhere = changes.freeze(&shop, &folder(&app, "."), None).await;
    assert!(matches!(elsewhere, Err(Error::NoChange)), "{elsewhere:?}");
    for id in ["..", "0123", "../../shop"] {
        assert!(matches!(changes.delete(id).await, Err(Error::NoChange)), "{id}");
    }
}

/// An app with the lesson about a change to `add`.
async fn lesson(options: &'static str) -> (App, String) {
    let mut app = repository(options).await;
    app.write("src/lib.rs", NEW);
    app.write("fresh.rs", "fn fresh() {}\n");
    let id = app.changes().freeze(&app.path("shop"), &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    let lesson = app.start().await;
    (app, lesson)
}

#[tokio::test]
async fn a_change_is_one_lesson_with_a_diagram() {
    let (mut app, text) = lesson("").await;
    assert!(text.contains("```diagram\n{\"boxes\":[{"), "{text}");
    let overview = app.tutor.overview();
    assert_eq!(overview.course.len(), 1);
    assert_eq!(overview.course[0].title, "What happens to a large sum?");
    assert!(!overview.planning);
    let covered: Vec<_> = overview.change.unwrap().files.iter().map(|file| file.in_lesson).collect();
    assert_eq!(covered, [false, true], "fresh.rs isn't in the lesson");

    app.tutor.plan();
    app.say("lesson", "make it long").await;
    assert_eq!(app.tutor.overview().course.len(), 1);
    let list = app.changes().list(&app.path("shop")).await.unwrap();
    assert_eq!(list.lessons[0].title, "What happens to a large sum?");
    app.tutor.close().await.unwrap();
    app.changes().delete(&list.lessons[0].id).await.unwrap();
    assert!(app.changes().list(&app.path("shop")).await.unwrap().lessons.is_empty());
}

#[tokio::test]
async fn the_agent_is_told_about_the_change_and_not_about_the_course_or_notes() {
    let (mut app, _) = lesson("").await;
    let id = app.changes().list(&app.path("shop")).await.unwrap().lessons[0].id.clone();
    app.open_change(&id).await;
    let told = app.say("lesson", "echo").await;
    assert!(
        told.contains("It is about one change")
            && told.contains("Write one lesson")
            && told.contains("there are no notes"),
        "{told}"
    );
    assert!(!told.contains("The course now"));
    assert!(!app.path("notes/shop.md").exists());

    let quote = "-    a + b\n+    a.saturating_add(b)".to_owned();
    let lines = Lines { path: "src/lib.rs".into(), start: 2, end: 3, quote, diff: true, ..Lines::default() };
    let thread = app.tutor.explain(lines, &Question::Own("echo".into()), Some("lesson")).await.unwrap();
    let told = app.answer(&thread.id).await;
    assert!(told.contains("```diff\n-    a + b\n+ ") && told.contains("lines with + the new ones"), "{told}");
    // After this comes the lesson, which echoed what it was told itself.
    let (rules, _) = told.split_once("The lesson they are reading:").unwrap();
    assert!(rules.contains("a frozen copy") && !rules.contains("Write one lesson"), "{rules}");
}

#[tokio::test]
async fn a_diagram_with_a_mistake_is_corrected_before_the_learner_sees_it() {
    let (app, text) = lesson("--bad-diagram").await;
    assert!(text.contains("Use the largest number") && !text.contains("add(a, b)"), "{text}");
    assert_eq!(app.tutor.conversation("lesson").messages.len(), 2, "the correction isn't part of the conversation");
}

#[tokio::test]
async fn a_diagram_that_stays_wrong_is_left_out() {
    let (_app, text) = lesson("--hopeless-diagram").await;
    assert!(!text.contains("```") && text.contains("**Your turn:**"), "{text}");
}

#[tokio::test]
async fn lessons_about_changes_move_with_the_project() {
    let app = repository("").await;
    let from = app.path("shop");
    app.write("src/lib.rs", NEW);
    let id = app.changes().freeze(&from, &found(&app, "main").await, None).await.unwrap();
    app.tutor.close().await.unwrap();
    let to = app.path("market");
    fs::rename(&from, &to).unwrap();
    assert!(app.changes().list(&to).await.unwrap().lessons.is_empty());

    app.changes().move_project(&from, &to).await.unwrap();
    let list = app.changes().list(&to).await.unwrap();
    assert_eq!(list.lessons.iter().map(|lesson| lesson.id.as_str()).collect::<Vec<_>>(), [id.as_str()]);
    let (project, _) = app.changes().open(&id).await.unwrap();
    assert!(app.changes().is_current(&project).await.unwrap());
}

#[tokio::test]
async fn lessons_about_changes_move_with_the_repository_around_the_project() {
    let app = App::new("").await;
    app.tutor.close().await.unwrap();
    let old = app.path("old");
    fs::create_dir_all(old.join("shop")).unwrap();
    fs::write(old.join("shop/lib.rs"), "fn a() {}\n").unwrap();
    git(&old, &["init", "--quiet", "--initial-branch=main"]);
    commit(&old, "Start");
    fs::write(old.join("shop/new.rs"), "fn b() {}\n").unwrap();
    let source = app.changes().list(&old.join("shop")).await.unwrap().found.remove(0).source;
    app.changes().freeze(&old.join("shop"), &source, None).await.unwrap();
    let new = app.path("new");
    fs::rename(&old, &new).unwrap();

    app.changes().move_project(&old.join("shop"), &new.join("shop")).await.unwrap();
    assert_eq!(app.changes().list(&new.join("shop")).await.unwrap().lessons.len(), 1);
}

#[tokio::test]
async fn a_lesson_about_a_change_goes_on_when_the_apps_own_folder_was_renamed() {
    let mut app = repository("").await;
    app.write("src/lib.rs", NEW);
    let id = app.changes().freeze(&app.path("shop"), &found(&app, "main").await, None).await.unwrap();
    app.open_change(&id).await;
    app.start().await;
    app.tutor.close().await.unwrap();
    let copy = |app: &App| app.path(&format!("state/changes/{id}"));
    for file in fs::read_dir(copy(&app)).unwrap() {
        let path = file.unwrap().path();
        if path.to_string_lossy().ends_with(".v2.json") {
            let link = format!("]({}/copy/shop/src/lib.rs:2)", copy(&app).display()).replace('\\', "/");
            let saved = fs::read_to_string(&path).unwrap().replace("](src/lib.rs:2)", &link);
            assert!(saved.contains(&link));
            fs::write(&path, saved).unwrap();
        }
    }
    let old = app.path("state/changes");
    fs::rename(&old, app.path("renamed")).unwrap();

    let changes = Changes::new(app.path("renamed"), std::env::var("PATH").unwrap());
    let titles: Vec<_> =
        changes.list(&app.path("shop")).await.unwrap().lessons.into_iter().map(|lesson| lesson.title).collect();
    assert_eq!(titles, ["What happens to a large sum?"]);
    let (project, _) = changes.open(&id).await.unwrap();
    let root = project.root().to_string_lossy().replace('\\', "/");
    app.reopen_change(&changes, &id).await;
    let lesson = app.tutor.conversation("lesson").messages.pop().unwrap().text;
    assert!(lesson.contains(&format!("]({root}/src/lib.rs:2)")), "{lesson}");
}

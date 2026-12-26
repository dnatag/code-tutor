//! What the page can ask for. Each command hands over to the tutor; `src/api.ts` is the other side.

use std::path::Path;

use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, State};
use tutor_core::{
    AgentOptions, Aim, ChangeList, Conversation, Course, Definition, Language, Lines, Overview, Profile, Question,
    Refusal, Result, Source, SourceFile, Technology, Thread,
};

use crate::desktop::Desktop;

#[tauri::command]
pub async fn overview(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Option<Overview>> {
    Ok(desktop.opened(&app).await?.map(|tutor| tutor.overview()))
}

#[tauri::command]
pub async fn courses(desktop: State<'_, Desktop>) -> Result<Vec<Course>> {
    desktop.courses().await
}

/// Takes a course off the list, until a project is opened or the app closes. Then it is deleted.
#[tauri::command]
pub async fn remove_course(desktop: State<'_, Desktop>, root: &str) -> Result<()> {
    desktop.remove_course(Path::new(root)).await
}

/// Undoes a removal.
#[tauri::command]
pub async fn bring_course_back(desktop: State<'_, Desktop>, root: &str) -> Result<()> {
    desktop.bring_course_back(Path::new(root)).await
}

/// Continues a course in the folder where its project is now, and opens it.
#[tauri::command]
pub async fn move_course(app: AppHandle, desktop: State<'_, Desktop>, from: &str, to: &str) -> Result<()> {
    desktop.move_course(&app, Path::new(from), Path::new(to)).await
}

/// Closes the project, to go back to the list of courses.
#[tauri::command]
pub async fn close_project(desktop: State<'_, Desktop>) -> Result<()> {
    desktop.leave().await
}

/// What the learner knows, also when no project is open.
#[tauri::command]
pub async fn profile(desktop: State<'_, Desktop>) -> Result<Profile> {
    desktop.profile().await
}

/// The language of the app.
#[tauri::command]
pub async fn language(desktop: State<'_, Desktop>) -> Result<Language> {
    Ok(desktop.language().await)
}

#[tauri::command]
pub async fn use_language(desktop: State<'_, Desktop>, language: Language) -> Result<()> {
    desktop.use_language(language).await
}

#[tauri::command]
pub async fn open_project(app: AppHandle, desktop: State<'_, Desktop>, path: &str) -> Result<()> {
    desktop.open(&app, Path::new(path)).await
}

#[tauri::command]
pub async fn files(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Vec<String>> {
    Ok(desktop.tutor(&app).await?.files().await)
}

/// Where a name in the file `from` is defined, the likeliest place first.
#[tauri::command]
pub async fn definitions(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    name: &str,
    from: &str,
) -> Result<Vec<Definition>> {
    Ok(desktop.tutor(&app).await?.definitions(name, from).await)
}

#[tauri::command]
pub async fn read_file(app: AppHandle, desktop: State<'_, Desktop>, path: &str) -> Result<SourceFile> {
    desktop.tutor(&app).await?.read(path).await
}

#[tauri::command]
pub async fn conversation(app: AppHandle, desktop: State<'_, Desktop>, talk: &str) -> Result<Conversation> {
    let (tutor, talk) = (desktop.tutor(&app).await?, talk.to_owned());
    let reading = spawn_blocking(move || tutor.conversation(&talk));
    Ok(reading.await.expect("reading a conversation does not panic"))
}

/// The lessons whose code has changed.
#[tauri::command]
pub async fn outdated_lessons(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Vec<String>> {
    let tutor = desktop.tutor(&app).await?;
    let comparing = spawn_blocking(move || tutor.outdated_lessons());
    Ok(comparing.await.expect("comparing the code does not panic"))
}

#[tauri::command]
pub async fn start_course(app: AppHandle, desktop: State<'_, Desktop>) -> Result<()> {
    desktop.tutor(&app).await?.start().await
}

#[tauri::command]
pub async fn plan_course(app: AppHandle, desktop: State<'_, Desktop>) -> Result<()> {
    desktop.tutor(&app).await?.plan();
    Ok(())
}

#[tauri::command]
pub async fn open_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str) -> Result<()> {
    desktop.tutor(&app).await?.open_lesson(lesson).await
}

#[tauri::command]
pub async fn finish_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str) -> Result<Option<String>> {
    desktop.tutor(&app).await?.finish_lesson(lesson).await
}

#[tauri::command]
pub async fn check_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str) -> Result<()> {
    desktop.tutor(&app).await?.check_lesson(lesson)
}

#[tauri::command]
pub async fn rebuild_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str) -> Result<()> {
    desktop.tutor(&app).await?.rebuild_lesson(lesson).await
}

#[tauri::command]
pub async fn add_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str) -> Result<()> {
    desktop.tutor(&app).await?.add_lesson(lesson).await
}

#[tauri::command]
pub async fn refuse_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str, refusal: Refusal) -> Result<()> {
    desktop.tutor(&app).await?.refuse_lesson(lesson, refusal).await
}

#[tauri::command]
pub async fn move_lesson(app: AppHandle, desktop: State<'_, Desktop>, lesson: &str, up: bool) -> Result<()> {
    desktop.tutor(&app).await?.move_lesson(lesson, up).await
}

/// Asks for more lessons to choose from.
#[tauri::command]
pub async fn find_lessons(app: AppHandle, desktop: State<'_, Desktop>, wish: &str) -> Result<()> {
    desktop.tutor(&app).await?.find_lessons(wish)
}

/// The learner opened the list of lessons, or closed it. Then the next lesson can be written.
#[tauri::command]
pub async fn choose_lessons(app: AppHandle, desktop: State<'_, Desktop>, open: bool) -> Result<()> {
    desktop.tutor(&app).await?.choose_lessons(open);
    Ok(())
}

#[tauri::command]
pub async fn rebuild_course(app: AppHandle, desktop: State<'_, Desktop>) -> Result<()> {
    desktop.tutor(&app).await?.rebuild_course().await
}

#[tauri::command]
pub async fn say(app: AppHandle, desktop: State<'_, Desktop>, talk: &str, text: &str) -> Result<()> {
    desktop.tutor(&app).await?.say(talk, text).await
}

#[tauri::command]
pub async fn lab_topics(app: AppHandle, desktop: State<'_, Desktop>, talk: &str) -> Result<()> {
    desktop.tutor(&app).await?.lab_topics(talk).await
}

#[tauri::command]
pub async fn lab(app: AppHandle, desktop: State<'_, Desktop>, talk: &str, topic: &str, guess: &str) -> Result<()> {
    desktop.tutor(&app).await?.lab(talk, topic, guess).await
}

#[tauri::command]
pub async fn explain(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    lines: Lines,
    question: Question,
    lesson: Option<&str>,
) -> Result<Thread> {
    desktop.tutor(&app).await?.explain(lines, &question, lesson).await
}

#[tauri::command]
pub async fn stop(app: AppHandle, desktop: State<'_, Desktop>, talk: &str) -> Result<()> {
    desktop.tutor(&app).await?.stop(talk)
}

#[tauri::command]
pub async fn remove(app: AppHandle, desktop: State<'_, Desktop>, talk: &str) -> Result<()> {
    desktop.tutor(&app).await?.remove(talk).await
}

#[tauri::command]
pub async fn agent_options(app: AppHandle, desktop: State<'_, Desktop>, agent: &str) -> Result<AgentOptions> {
    desktop.tutor(&app).await?.options(agent).await
}

#[tauri::command]
pub async fn choose_agent(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    agent: &str,
    model: Option<&str>,
    thinking: Option<&str>,
) -> Result<()> {
    desktop.tutor(&app).await?.choose(agent, model, thinking).await
}

#[tauri::command]
pub async fn use_profile(desktop: State<'_, Desktop>, profile: Profile) -> Result<Profile> {
    desktop.use_profile(&profile).await
}

/// What the learner wants from the open project.
#[tauri::command]
pub async fn use_aim(app: AppHandle, desktop: State<'_, Desktop>, aim: Aim) -> Result<()> {
    desktop.tutor(&app).await?.use_aim(aim).await
}

/// What the open project is built with.
#[tauri::command]
pub async fn stack(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Vec<Technology>> {
    Ok(desktop.tutor(&app).await?.stack().await)
}

/// Unfinished work in the project's repository, and the lessons about it.
#[tauri::command]
pub async fn changes(app: AppHandle, desktop: State<'_, Desktop>) -> Result<ChangeList> {
    let tutor = desktop.tutor(&app).await?;
    desktop.changes().await.list(tutor.project().original()).await
}

/// Copies a change and opens it in place of the project. The lesson starts with `start_course`.
#[tauri::command]
pub async fn teach_change(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    source: Source,
    base: Option<&str>,
) -> Result<()> {
    let tutor = desktop.tutor(&app).await?;
    let id = desktop.changes().await.freeze(tutor.project().original(), &source, base).await?;
    desktop.open_change(&app, &id).await
}

#[tauri::command]
pub async fn open_change(app: AppHandle, desktop: State<'_, Desktop>, id: &str) -> Result<()> {
    desktop.open_change(&app, id).await
}

#[tauri::command]
pub async fn delete_change(desktop: State<'_, Desktop>, id: &str) -> Result<()> {
    desktop.changes().await.delete(id).await
}

/// Whether the original of the open change is still as it was when it was copied.
#[tauri::command]
pub async fn change_is_current(app: AppHandle, desktop: State<'_, Desktop>) -> Result<bool> {
    let tutor = desktop.tutor(&app).await?;
    desktop.changes().await.is_current(tutor.project()).await
}

//! What the page can ask for. Each command hands over to the tutor; `src/api.ts` is the other side.

use std::path::Path;

use tauri::{AppHandle, State};
use tutor_core::{Conversation, Models, Overview, RecentProject, Result, SourceFile, Thread};

use crate::desktop::Desktop;

#[tauri::command]
pub async fn overview(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Option<Overview>> {
    Ok(desktop.opened(&app).await?.map(|tutor| tutor.overview()))
}

#[tauri::command]
pub async fn recent_projects(desktop: State<'_, Desktop>) -> Result<Vec<RecentProject>> {
    desktop.store.recent().await
}

#[tauri::command]
pub async fn open_project(app: AppHandle, desktop: State<'_, Desktop>, path: &str) -> Result<()> {
    desktop.open(&app, Path::new(path)).await
}

#[tauri::command]
pub async fn files(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Vec<String>> {
    Ok(desktop.tutor(&app).await?.files().await)
}

#[tauri::command]
pub async fn read_file(app: AppHandle, desktop: State<'_, Desktop>, path: &str) -> Result<SourceFile> {
    desktop.tutor(&app).await?.read(path).await
}

#[tauri::command]
pub async fn conversation(app: AppHandle, desktop: State<'_, Desktop>, talk: &str) -> Result<Conversation> {
    Ok(desktop.tutor(&app).await?.conversation(talk))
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
pub async fn say(app: AppHandle, desktop: State<'_, Desktop>, talk: &str, text: &str) -> Result<()> {
    desktop.tutor(&app).await?.say(talk, text).await
}

#[tauri::command]
pub async fn explain(
    app: AppHandle,
    desktop: State<'_, Desktop>,
    path: &str,
    start: usize,
    end: usize,
    question: &str,
    lesson: Option<&str>,
) -> Result<Thread> {
    desktop.tutor(&app).await?.explain(path, start, end, question, lesson).await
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
pub async fn models(app: AppHandle, desktop: State<'_, Desktop>) -> Result<Models> {
    desktop.tutor(&app).await?.models().await
}

#[tauri::command]
pub async fn use_model(app: AppHandle, desktop: State<'_, Desktop>, model: &str) -> Result<()> {
    desktop.tutor(&app).await?.use_model(model).await
}

#[tauri::command]
pub async fn use_agent(app: AppHandle, desktop: State<'_, Desktop>, agent: &str) -> Result<()> {
    desktop.tutor(&app).await?.use_agent(agent).await
}

#[tauri::command]
pub async fn use_background(app: AppHandle, desktop: State<'_, Desktop>, text: &str) -> Result<String> {
    desktop.tutor(&app).await?.use_background(text).await
}

//! The desktop app: a window, and the commands its page can call.

mod commands;
mod desktop;

use tauri::{Manager, RunEvent};

use crate::desktop::Desktop;

pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_opener::init());
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio::init()).plugin(tauri_plugin_wdio_webdriver::init());

    builder
        .setup(|app| {
            app.manage(Desktop::new(&app.path().home_dir()?));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::overview,
            commands::courses,
            commands::leftovers,
            commands::remove_course,
            commands::bring_course_back,
            commands::move_course,
            commands::close_project,
            commands::profile,
            commands::language,
            commands::use_language,
            commands::open_project,
            commands::files,
            commands::definitions,
            commands::read_file,
            commands::conversation,
            commands::outdated_lessons,
            commands::start_course,
            commands::plan_course,
            commands::open_lesson,
            commands::finish_lesson,
            commands::check_lesson,
            commands::rebuild_lesson,
            commands::rebuild_course,
            commands::add_lesson,
            commands::refuse_lesson,
            commands::move_lesson,
            commands::find_lessons,
            commands::choose_lessons,
            commands::say,
            commands::another_way,
            commands::lab_topics,
            commands::lab,
            commands::explain,
            commands::stop,
            commands::remove,
            commands::agent_options,
            commands::choose_agent,
            commands::use_profile,
            commands::use_aim,
            commands::stack,
            commands::changes,
            commands::teach_change,
            commands::open_change,
            commands::delete_change,
            commands::change_is_current,
        ])
        .build(tauri::generate_context!())
        .expect("the app's own configuration is valid")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                tauri::async_runtime::block_on(app.state::<Desktop>().close());
            }
        });
}

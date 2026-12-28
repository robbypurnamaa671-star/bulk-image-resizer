mod commands;
mod settings;
mod state;

use std::path::Path;
use std::sync::{Arc, Mutex};

use resizer_core::session::Session;
use tauri::{Emitter, Manager};

use crate::state::{AppState, Gate};

/// Command-line arguments that name existing files or folders ("Open with").
fn path_args(args: impl IntoIterator<Item = String>, cwd: &Path) -> Vec<String> {
    args.into_iter()
        .skip(1)
        .map(|a| cwd.join(a))
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

pub fn run() {
    tauri::Builder::default()
        // Two instances would write the same session files.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let paths = path_args(args, Path::new(&cwd));
            if !paths.is_empty() {
                let _ = app.emit("open-paths", paths);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            let cache_dir = app.path().app_cache_dir()?;
            let session = Session::load(&data_dir, &cache_dir)?;
            let cwd = std::env::current_dir().unwrap_or_default();
            app.manage(Arc::new(AppState {
                session: Mutex::new(session),
                settings: Mutex::new(settings::load(&data_dir.join("settings.json"))),
                history: Mutex::new(settings::load(&data_dir.join("history.json"))),
                run: Mutex::new(Default::default()),
                thumb_dir: cache_dir.join("thumbs"),
                data_dir,
                thumbs: Gate::new(3),
                launch_paths: Mutex::new(path_args(std::env::args(), &cwd)),
                exporting: Mutex::new(false),
            }));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::take_launch_paths,
            commands::add_paths,
            commands::remove_items,
            commands::clear_library,
            commands::save_settings,
            commands::preview_size,
            commands::get_thumbnail,
            commands::start_processing,
            commands::set_paused,
            commands::cancel_processing,
            commands::dismiss_interrupted,
            commands::export_zip,
            commands::clear_history,
            commands::reveal,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the application");
}

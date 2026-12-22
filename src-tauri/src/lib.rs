pub mod audio;
mod commands;
mod denoise;
mod error;
mod export;
pub mod fillers;
mod glossary;
mod loudness;
pub mod model_store;
pub mod models;
mod project_store;
mod sample_store;
mod session;
mod timeline;
pub mod transcribe;

#[cfg(test)]
pub mod test_sync {
    use std::sync::Mutex;
    pub static ENV_LOCK: Mutex<()> = Mutex::new(());
}

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::get_model_status,
            commands::download_speech_model,
            commands::create_new_project,
            commands::open_existing_project,
            commands::list_samples,
            commands::list_sample_recordings,
            commands::open_sample_project,
            commands::close_project,
            commands::list_recent_projects,
            commands::current_project,
            commands::apply_edit,
            commands::undo_edit,
            commands::redo_edit,
            commands::review_candidates,
            commands::render_preview,
            commands::render_original_preview,
            commands::export_media,
            commands::transcribe_open_project,
            commands::cancel_transcription
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

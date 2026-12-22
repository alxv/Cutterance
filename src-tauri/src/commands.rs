use crate::error::EngineError;
use crate::fillers::mark_fillers;
use crate::model_store::{download_model, model_path, model_status};
use crate::models::{
    CreateProjectRequest, EditCommand, ExportRequest, ModelStatus, PreviewPayload, ProgressEvent,
    Project, RecentProject, SampleRecording, SampleSummary,
};
use crate::project_store::{create_project, list_recent_projects as load_recent_projects, load_project};
use crate::sample_store::{
    list_sample_recordings as load_sample_recordings, list_samples as load_samples, open_sample,
};
use crate::session::{ReviewState, Session};
use crate::transcribe::{merge_track_words, transcribe_working_wav};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub session: Mutex<Option<Session>>,
    pub cancel_transcription: AtomicBool,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            session: Mutex::new(None),
            cancel_transcription: AtomicBool::new(false),
        }
    }
}

#[tauri::command]
pub fn get_model_status() -> Result<ModelStatus, String> {
    model_status().map_err(Into::into)
}

#[tauri::command]
pub fn download_speech_model(app: AppHandle) -> Result<ModelStatus, String> {
    download_model(|downloaded, total| {
        let _ = app.emit(
            "model-progress",
            ProgressEvent {
                stage: "model".to_string(),
                completed: downloaded.min(u32::MAX as u64) as u32,
                total: total.unwrap_or(0).min(u32::MAX as u64) as u32,
                message: "Downloading the English speech model".to_string(),
            },
        );
    })
    .map_err(String::from)?;
    model_status().map_err(Into::into)
}

#[tauri::command]
pub fn create_new_project(
    request: CreateProjectRequest,
    state: State<AppState>,
) -> Result<Project, String> {
    let project = create_project(request).map_err(String::from)?;
    *state.session.lock().map_err(lock_error)? = Some(Session::new(project.clone()));
    Ok(project)
}

#[tauri::command]
pub fn open_existing_project(folder: String, state: State<AppState>) -> Result<Project, String> {
    let project = load_project(&PathBuf::from(folder)).map_err(String::from)?;
    *state.session.lock().map_err(lock_error)? = Some(Session::new(project.clone()));
    Ok(project)
}

#[tauri::command]
pub fn list_samples(app: AppHandle) -> Result<Vec<SampleSummary>, String> {
    load_samples(resource_dir(&app)).map_err(Into::into)
}

#[tauri::command]
pub fn list_sample_recordings(app: AppHandle) -> Result<Vec<SampleRecording>, String> {
    load_sample_recordings(resource_dir(&app)).map_err(Into::into)
}

#[tauri::command]
pub fn open_sample_project(
    sample_id: String,
    app: AppHandle,
    state: State<AppState>,
) -> Result<Project, String> {
    let project = open_sample(&sample_id, resource_dir(&app)).map_err(String::from)?;
    *state.session.lock().map_err(lock_error)? = Some(Session::new(project.clone()));
    Ok(project)
}

#[tauri::command]
pub fn close_project(state: State<AppState>) -> Result<(), String> {
    *state.session.lock().map_err(lock_error)? = None;
    Ok(())
}

#[tauri::command]
pub fn list_recent_projects() -> Result<Vec<RecentProject>, String> {
    load_recent_projects().map_err(Into::into)
}

#[tauri::command]
pub fn current_project(state: State<AppState>) -> Result<Project, String> {
    let session = state.session.lock().map_err(lock_error)?;
    session
        .as_ref()
        .map(|session| session.project.clone())
        .ok_or_else(|| EngineError::NoProject.to_string())
}

#[tauri::command]
pub fn apply_edit(command: EditCommand, state: State<AppState>) -> Result<Project, String> {
    with_session(&state, |session| session.apply(command).map_err(String::from))
}

#[tauri::command]
pub fn undo_edit(state: State<AppState>) -> Result<Project, String> {
    with_session(&state, |session| session.undo().map_err(String::from))
}

#[tauri::command]
pub fn redo_edit(state: State<AppState>) -> Result<Project, String> {
    with_session(&state, |session| session.redo().map_err(String::from))
}

#[tauri::command]
pub fn review_candidates(state: State<AppState>) -> Result<ReviewState, String> {
    let session = state.session.lock().map_err(lock_error)?;
    session
        .as_ref()
        .map(|session| session.review_state())
        .ok_or_else(|| EngineError::NoProject.to_string())
}

#[tauri::command]
pub fn render_preview(state: State<AppState>) -> Result<PreviewPayload, String> {
    with_session(&state, |session| session.render_preview().map_err(String::from))
}

#[tauri::command]
pub fn render_original_preview(state: State<AppState>) -> Result<PreviewPayload, String> {
    with_session(&state, |session| {
        session.render_original_preview().map_err(String::from)
    })
}

#[tauri::command]
pub fn export_media(request: ExportRequest, state: State<AppState>) -> Result<(), String> {
    with_session(&state, |session| session.export(&request).map_err(String::from))
}

#[tauri::command]
pub fn cancel_transcription(state: State<AppState>) {
    state.cancel_transcription.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn transcribe_open_project(app: AppHandle, state: State<AppState>) -> Result<Project, String> {
    state.cancel_transcription.store(false, Ordering::SeqCst);
    let model = model_path().map_err(String::from)?;
    let project = {
        let session = state.session.lock().map_err(lock_error)?;
        session
            .as_ref()
            .map(|session| session.project.clone())
            .ok_or_else(|| EngineError::NoProject.to_string())?
    };

    let mut track_words = Vec::new();
    let track_count = project.tracks.len() as u32;
    for (index, track) in project.tracks.iter().enumerate() {
        let words = transcribe_working_wav(
            PathBuf::from(&track.working_wav_path).as_path(),
            &model,
            &track.speaker_id,
            track.offset_ms,
            &state.cancel_transcription,
            |completed, total| {
                let _ = app.emit(
                    "transcribe-progress",
                    ProgressEvent {
                        stage: "transcribe".to_string(),
                        completed,
                        total,
                        message: format!(
                            "Transcribing track {} of {}",
                            index + 1,
                            track_count
                        ),
                    },
                );
            },
        );
        match words {
            Ok(words) => track_words.push(words),
            Err(EngineError::Cancelled) => {
                let mut partial = project.clone();
                partial.words = merge_track_words(track_words);
                mark_fillers(&mut partial.words);
                persist_project(&state, partial.clone())?;
                return Ok(partial);
            }
            Err(error) => return Err(error.into()),
        }
    }

    let mut finished = project;
    finished.words = merge_track_words(track_words);
    mark_fillers(&mut finished.words);
    finished.transcription_complete = true;
    persist_project(&state, finished.clone())?;
    Ok(finished)
}

fn persist_project(state: &State<AppState>, project: Project) -> Result<(), String> {
    let mut session = state.session.lock().map_err(lock_error)?;
    let current = session
        .as_mut()
        .ok_or_else(|| EngineError::NoProject.to_string())?;
    current.replace_project(project).map_err(String::from)
}

fn with_session<T>(
    state: &State<AppState>,
    work: impl FnOnce(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    let mut session = state.session.lock().map_err(lock_error)?;
    let current = session
        .as_mut()
        .ok_or_else(|| EngineError::NoProject.to_string())?;
    work(current)
}

fn resource_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().resource_dir().ok()
}

fn lock_error<T>(_: T) -> String {
    "The project lock failed. Restart Cutterance and reopen the project.".to_string()
}

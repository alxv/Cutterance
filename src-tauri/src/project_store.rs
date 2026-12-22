use crate::audio::decode_to_working_wav;
use crate::error::{EngineError, EngineResult};
use crate::models::{
    AUTOSAVE_FILE_NAME, CreateProjectRequest, DEFAULT_LOUDNESS_LUFS, MAX_TRACK_COUNT, Project,
    Speaker, Track,
};
use directories::UserDirs;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn create_project(request: CreateProjectRequest) -> EngineResult<Project> {
    let track_count = request.source_paths.len();
    if track_count == 0 || track_count > MAX_TRACK_COUNT {
        return Err(EngineError::TrackCount { count: track_count });
    }

    let folder = unique_project_folder(&request.name)?;
    fs::create_dir_all(folder.join("media"))?;

    let mut tracks = Vec::new();
    let mut speakers = Vec::new();
    for (index, source) in request.source_paths.iter().enumerate() {
        let source_path = PathBuf::from(source);
        if !source_path.exists() {
            return Err(EngineError::DamagedFile {
                path: source_path,
                reason: "The file does not exist.".to_string(),
            });
        }
        let speaker_id = Uuid::new_v4().to_string();
        let track_id = Uuid::new_v4().to_string();
        let working = folder.join("media").join(format!("{track_id}.wav"));
        let duration_ms = decode_to_working_wav(&source_path, &working)?;
        speakers.push(Speaker {
            id: speaker_id.clone(),
            name: default_speaker_name(index, &source_path),
        });
        tracks.push(Track {
            id: track_id,
            speaker_id,
            source_path: source_path.to_string_lossy().to_string(),
            working_wav_path: working.to_string_lossy().to_string(),
            offset_ms: 0,
            denoise_enabled: false,
            denoise_strength: 0.7,
            duration_ms,
        });
    }

    let project = Project {
        id: Uuid::new_v4().to_string(),
        name: request.name,
        folder: folder.to_string_lossy().to_string(),
        tracks,
        speakers,
        words: Vec::new(),
        glossary: Vec::new(),
        accepted_pauses: Vec::new(),
        loudness_lufs: DEFAULT_LOUDNESS_LUFS,
        transcription_complete: false,
    };
    save_project(&project)?;
    Ok(project)
}

pub fn load_project(folder: &Path) -> EngineResult<Project> {
    let path = folder.join(AUTOSAVE_FILE_NAME);
    let contents = fs::read_to_string(&path)?;
    let project = serde_json::from_str(&contents)?;
    Ok(hydrate_word_sources(resolve_project_paths(folder, project)))
}

fn hydrate_word_sources(mut project: Project) -> Project {
    let offsets: Vec<(String, i32)> = project
        .tracks
        .iter()
        .map(|track| (track.speaker_id.clone(), track.offset_ms))
        .collect();
    for word in &mut project.words {
        let offset_ms = offsets
            .iter()
            .find(|(speaker_id, _)| speaker_id == &word.speaker_id)
            .map(|(_, offset_ms)| *offset_ms)
            .unwrap_or(0);
        word.hydrate_source_times(offset_ms);
    }
    project
}

pub fn allocate_project_folder(name: &str) -> EngineResult<PathBuf> {
    unique_project_folder(name)
}

pub fn list_recent_projects() -> EngineResult<Vec<crate::models::RecentProject>> {
    let root = projects_root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut recents = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let folder = entry.path();
        if !folder.is_dir() || folder.extension().and_then(|value| value.to_str()) != Some("cutterance")
        {
            continue;
        }
        let Ok(project) = load_project(&folder) else {
            continue;
        };
        recents.push(crate::models::RecentProject {
            name: project.name,
            folder: folder.to_string_lossy().to_string(),
            folder_name: folder
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("episode")
                .to_string(),
            modified_ms: modified_ms(&folder.join(AUTOSAVE_FILE_NAME)),
        });
    }
    recents.sort_by(|left, right| right.modified_ms.cmp(&left.modified_ms));
    Ok(recents)
}

fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn resolve_project_paths(folder: &Path, mut project: Project) -> Project {
    project.folder = folder.to_string_lossy().to_string();
    for track in &mut project.tracks {
        track.source_path = absolutize(folder, &track.source_path);
        track.working_wav_path = absolutize(folder, &track.working_wav_path);
    }
    project
}

fn absolutize(folder: &Path, value: &str) -> String {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        value.to_string()
    } else {
        folder.join(path).to_string_lossy().to_string()
    }
}

pub fn save_project(project: &Project) -> EngineResult<()> {
    let folder = PathBuf::from(&project.folder);
    fs::create_dir_all(&folder)?;
    let path = folder.join(AUTOSAVE_FILE_NAME);
    let temporary = folder.join("project.json.part");
    let contents = serde_json::to_string_pretty(project)?;
    fs::write(&temporary, contents)?;
    fs::rename(&temporary, &path)?;
    Ok(())
}

fn unique_project_folder(name: &str) -> EngineResult<PathBuf> {
    let root = projects_root()?;
    fs::create_dir_all(&root)?;
    let safe_name = sanitize_name(name);
    let mut folder = root.join(format!("{safe_name}.cutterance"));
    let mut suffix = 2;
    while folder.exists() {
        folder = root.join(format!("{safe_name}-{suffix}.cutterance"));
        suffix += 1;
    }
    Ok(folder)
}

fn projects_root() -> EngineResult<PathBuf> {
    if let Ok(override_dir) = std::env::var("CUTTERANCE_PROJECTS_DIR") {
        return Ok(PathBuf::from(override_dir));
    }
    let dirs = UserDirs::new()
        .ok_or_else(|| EngineError::message("Could not find the Documents folder."))?;
    let documents = dirs
        .document_dir()
        .ok_or_else(|| EngineError::message("Could not find the Documents folder."))?;
    Ok(documents.join("Cutterance"))
}

#[cfg(test)]
mod tests {
    use super::create_project;
    use crate::audio::wav::write_wav_mono_i16;
    use crate::models::CreateProjectRequest;
    use std::fs;

    #[test]
    fn importing_audio_leaves_the_original_file_unchanged() {
        let _guard = crate::test_sync::ENV_LOCK.lock().expect("project test lock");
        let root = std::env::temp_dir().join("cutterance-project-test");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("temp root");
        unsafe {
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &root);
        }

        let source = root.join("host.wav");
        write_wav_mono_i16(&source, 48_000, &[0, 1000, -1000, 250]).expect("source wav");
        let original = fs::read(&source).expect("read original");

        let project = create_project(CreateProjectRequest {
            name: "pilot".to_string(),
            source_paths: vec![source.to_string_lossy().to_string()],
        })
        .expect("create project");

        assert_eq!(fs::read(&source).expect("reread original"), original);
        assert_eq!(project.tracks.len(), 1);
        assert!(std::path::Path::new(&project.tracks[0].working_wav_path).exists());
        assert!(std::path::Path::new(&project.folder).join("project.json").exists());

        let recents = super::list_recent_projects().expect("recent projects");
        let listed = recents
            .iter()
            .find(|recent| recent.folder == project.folder)
            .expect("listed recent project");
        assert_eq!(listed.folder_name, "pilot");
    }
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.trim_matches('-').is_empty() {
        "episode".to_string()
    } else {
        cleaned
    }
}

fn default_speaker_name(index: usize, path: &Path) -> String {
    path.file_stem()
        .and_then(|value| value.to_str())
        .map(|value| value.to_string())
        .unwrap_or_else(|| format!("Speaker {}", index + 1))
}

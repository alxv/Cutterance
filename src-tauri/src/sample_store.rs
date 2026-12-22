use crate::error::{EngineError, EngineResult};
use crate::models::{Project, SampleRecording, SampleSummary};
use crate::project_store::{allocate_project_folder, load_project, save_project};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

const CATALOG_FILE_NAME: &str = "catalog.json";
const RECORDINGS_DIR_NAME: &str = "recordings";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SampleCatalog {
    samples: Vec<CatalogSample>,
    recordings: Vec<CatalogRecording>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogSample {
    id: String,
    name: String,
    summary: String,
    speaker_count: u32,
    project_folder: String,
    try_this: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogRecording {
    id: String,
    name: String,
    group: String,
    file_name: String,
}

pub fn list_samples(resource_dir: Option<PathBuf>) -> EngineResult<Vec<SampleSummary>> {
    let catalog = read_catalog(&samples_root(resource_dir)?)?;
    Ok(catalog
        .samples
        .into_iter()
        .map(|sample| SampleSummary {
            id: sample.id,
            name: sample.name,
            summary: sample.summary,
            speaker_count: sample.speaker_count,
            try_this: sample.try_this,
        })
        .collect())
}

pub fn list_sample_recordings(resource_dir: Option<PathBuf>) -> EngineResult<Vec<SampleRecording>> {
    let root = samples_root(resource_dir)?;
    let catalog = read_catalog(&root)?;
    catalog
        .recordings
        .into_iter()
        .map(|recording| {
            let path = root.join(RECORDINGS_DIR_NAME).join(&recording.file_name);
            if !path.exists() {
                return Err(EngineError::DamagedFile {
                    path,
                    reason: "The sample recording is missing.".to_string(),
                });
            }
            Ok(SampleRecording {
                id: recording.id,
                name: recording.name,
                group: recording.group,
                path: path.to_string_lossy().to_string(),
            })
        })
        .collect()
}

pub fn open_sample(sample_id: &str, resource_dir: Option<PathBuf>) -> EngineResult<Project> {
    let root = samples_root(resource_dir)?;
    let catalog = read_catalog(&root)?;
    let sample = catalog
        .samples
        .iter()
        .find(|sample| sample.id == sample_id)
        .ok_or_else(|| EngineError::message("That sample project is not in this install."))?;
    let source_folder = root.join(&sample.project_folder);
    if !source_folder.join("project.json").exists() {
        return Err(EngineError::DamagedFile {
            path: source_folder,
            reason: "The sample project is incomplete.".to_string(),
        });
    }

    let destination = allocate_project_folder(&sample.name)?;
    copy_dir(&source_folder, &destination)?;
    let mut project = load_project(&destination)?;
    project.name = sample.name.clone();
    save_project(&project)?;
    Ok(project)
}

pub fn samples_root(resource_dir: Option<PathBuf>) -> EngineResult<PathBuf> {
    if let Ok(override_dir) = std::env::var("CUTTERANCE_SAMPLES_DIR") {
        return Ok(PathBuf::from(override_dir));
    }

    sample_root_candidates(resource_dir)
        .into_iter()
        .find(|path| is_complete_samples_root(path))
        .map(canonicalize_or_keep)
        .ok_or_else(|| EngineError::message("The sample projects are missing from this install."))
}

fn sample_root_candidates(resource_dir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(resource_dir) = resource_dir {
        candidates.push(resource_dir.join("samples"));
        candidates.push(resource_dir.join("_up_").join("samples"));
        candidates.push(resource_dir.join("../samples"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples"));
    if let Ok(current_dir) = std::env::current_dir() {
        candidates.push(current_dir.join("samples"));
        candidates.push(current_dir.join("../samples"));
    }
    candidates
}

fn is_complete_samples_root(path: &Path) -> bool {
    let Ok(catalog) = read_catalog(path) else {
        return false;
    };
    !catalog.samples.is_empty()
        && catalog.samples.iter().all(|sample| {
            path.join(&sample.project_folder)
                .join("project.json")
                .exists()
        })
        && catalog.recordings.iter().all(|recording| {
            path.join(RECORDINGS_DIR_NAME)
                .join(&recording.file_name)
                .exists()
        })
}

fn canonicalize_or_keep(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

fn read_catalog(root: &Path) -> EngineResult<SampleCatalog> {
    let path = root.join(CATALOG_FILE_NAME);
    let contents = fs::read_to_string(&path)?;
    Ok(serde_json::from_str(&contents)?)
}

fn copy_dir(from: &Path, to: &Path) -> EngineResult<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let destination = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{list_sample_recordings, list_samples, open_sample};
    use crate::audio::wav::write_wav_mono_i16;
    use crate::models::{DEFAULT_LOUDNESS_LUFS, Project, Speaker, Track};
    use crate::project_store::save_project;
    use std::fs;
    use std::path::{Path, PathBuf};
    use crate::test_sync::ENV_LOCK;

    #[test]
    fn opening_a_sample_copies_it_and_rewrites_relative_paths() {
        let _guard = ENV_LOCK.lock().expect("sample test lock");
        let root = std::env::temp_dir().join("cutterance-sample-open-test");
        let _ = fs::remove_dir_all(&root);
        let samples = root.join("samples");
        let projects = root.join("projects");
        write_fixture_sample(&samples);
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", &samples);
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &projects);
        }

        let bundled_json =
            fs::read_to_string(samples.join("projects/solo-first-cut.cutterance/project.json"))
                .expect("bundled json");
        let opened = open_sample("solo-first-cut", None).expect("open sample");

        assert!(opened.folder.starts_with(projects.to_string_lossy().as_ref()));
        assert!(Path::new(&opened.tracks[0].working_wav_path).is_absolute());
        assert!(Path::new(&opened.tracks[0].working_wav_path).exists());
        assert!(Path::new(&opened.tracks[0].source_path).exists());
        assert_eq!(
            fs::read_to_string(samples.join("projects/solo-first-cut.cutterance/project.json"))
                .expect("reread bundled json"),
            bundled_json
        );
        assert_eq!(list_samples(None).expect("list").len(), 1);
        assert_eq!(list_sample_recordings(None).expect("recordings").len(), 1);
    }

    #[test]
    fn bundled_sample_projects_include_transcripts_and_working_audio() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
        for folder in [
            "projects/solo-first-cut.cutterance",
            "projects/interview-local-editing.cutterance",
        ] {
            let project_folder = root.join(folder);
            let project: crate::models::Project = serde_json::from_str(
                &fs::read_to_string(project_folder.join("project.json")).expect("sample project"),
            )
            .expect("sample json");
            assert!(project.transcription_complete);
            assert!(!project.words.is_empty());
            for track in project.tracks {
                assert!(project_folder.join(track.working_wav_path).exists());
                assert!(project_folder.join(track.source_path).exists());
            }
        }
    }

    #[test]
    fn opening_the_bundled_solo_sample_creates_a_playable_copy() {
        let _guard = ENV_LOCK.lock().expect("sample test lock");
        let projects = std::env::temp_dir().join("cutterance-bundled-open-test");
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
        let _ = fs::remove_dir_all(&projects);
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", &samples);
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &projects);
        }

        let opened = open_sample("solo-first-cut", None).expect("open bundled solo sample");
        assert!(opened.transcription_complete);
        assert!(opened.words.iter().any(|word| word.is_filler));
        assert!(Path::new(&opened.tracks[0].working_wav_path).exists());
        assert!(opened.folder.starts_with(projects.to_string_lossy().as_ref()));

        let interview = open_sample("interview-local-editing", None).expect("open bundled interview");
        assert_eq!(interview.tracks.len(), 2);
        assert!(interview.words.iter().any(|word| word.speaker_id == "speaker-guest"));
        assert!(Path::new(&interview.tracks[1].working_wav_path).exists());
    }

    #[test]
    fn unknown_sample_id_fails() {
        let _guard = ENV_LOCK.lock().expect("sample test lock");
        let root = std::env::temp_dir().join("cutterance-sample-missing-test");
        let _ = fs::remove_dir_all(&root);
        write_fixture_sample(&root.join("samples"));
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", root.join("samples"));
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", root.join("projects"));
        }

        let error = open_sample("missing", None).expect_err("missing sample");
        assert!(error.to_string().contains("not in this install"));
    }

    fn write_fixture_sample(samples: &Path) {
        let project_folder = samples.join("projects/solo-first-cut.cutterance");
        fs::create_dir_all(project_folder.join("media")).expect("media");
        fs::create_dir_all(project_folder.join("recordings")).expect("recordings");
        fs::create_dir_all(samples.join("recordings")).expect("sample recordings");
        fs::write(
            samples.join("catalog.json"),
            r#"{
              "samples": [{
                "id": "solo-first-cut",
                "name": "The first cut",
                "summary": "Fixture",
                "speakerCount": 1,
                "projectFolder": "projects/solo-first-cut.cutterance",
                "tryThis": ["Cut a filler"]
              }],
              "recordings": [{
                "id": "solo-first-cut",
                "name": "Solo sample recording",
                "group": "solo",
                "fileName": "solo-first-cut.wav"
              }]
            }"#,
        )
        .expect("catalog");

        let working = project_folder.join("media/host.wav");
        write_wav_mono_i16(&working, 48_000, &[0, 1200, -800, 400]).expect("working wav");
        fs::copy(&working, project_folder.join("recordings/solo-first-cut.wav")).expect("source");
        fs::copy(&working, samples.join("recordings/solo-first-cut.wav")).expect("standalone");

        let project = Project {
            id: "sample-solo-first-cut".to_string(),
            name: "The first cut".to_string(),
            folder: ".".to_string(),
            tracks: vec![Track {
                id: "track-host".to_string(),
                speaker_id: "speaker-host".to_string(),
                source_path: "recordings/solo-first-cut.wav".to_string(),
                working_wav_path: "media/host.wav".to_string(),
                offset_ms: 0,
                denoise_enabled: false,
                denoise_strength: 0.7,
                duration_ms: 1,
            }],
            speakers: vec![Speaker {
                id: "speaker-host".to_string(),
                name: "Host".to_string(),
            }],
            words: Vec::new(),
            glossary: vec!["Cutterance".to_string()],
            accepted_pauses: Vec::new(),
            loudness_lufs: DEFAULT_LOUDNESS_LUFS,
            transcription_complete: true,
        };
        let mut bundled = project.clone();
        bundled.folder = project_folder.to_string_lossy().to_string();
        save_project(&bundled).expect("save fixture");
        let relative = serde_json::to_string_pretty(&project).expect("relative json");
        fs::write(project_folder.join("project.json"), relative).expect("write relative json");
    }
}

use crate::audio::wav::read_wav_mono;
use crate::audio::wav::write_wav_mono_i16;
use crate::denoise::denoise_mono;
use crate::error::{EngineError, EngineResult};
use crate::export::export_project;
use crate::fillers::{pause_candidates, resolve_accepted_pauses};
use crate::glossary::suggestions;
use crate::loudness::normalize_to_target;
use crate::models::{
    EditCommand, ExportRequest, PREVIEW_FILE_NAME, PROJECT_SAMPLE_RATE_HZ, PreviewPayload, Project,
};
use crate::project_store::save_project;
use crate::timeline::{
    kept_ranges, mix_tracks, project_duration_ms, render_kept_audio, timed_words,
};
use std::path::{Path, PathBuf};

const UNDO_LIMIT: usize = 100;

pub struct Session {
    pub project: Project,
    undo_stack: Vec<Project>,
    redo_stack: Vec<Project>,
}

impl Session {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn apply(&mut self, command: EditCommand) -> EngineResult<Project> {
        self.push_undo();
        apply_command(&mut self.project, command)?;
        save_project(&self.project)?;
        Ok(self.project.clone())
    }

    pub fn undo(&mut self) -> EngineResult<Project> {
        let Some(previous) = self.undo_stack.pop() else {
            return Ok(self.project.clone());
        };
        self.redo_stack.push(self.project.clone());
        self.project = previous;
        save_project(&self.project)?;
        Ok(self.project.clone())
    }

    pub fn redo(&mut self) -> EngineResult<Project> {
        let Some(next) = self.redo_stack.pop() else {
            return Ok(self.project.clone());
        };
        self.undo_stack.push(self.project.clone());
        self.project = next;
        save_project(&self.project)?;
        Ok(self.project.clone())
    }

    pub fn replace_project(&mut self, project: Project) -> EngineResult<()> {
        self.project = project;
        self.undo_stack.clear();
        self.redo_stack.clear();
        save_project(&self.project)
    }

    pub fn render_preview(&self) -> EngineResult<PreviewPayload> {
        let rendered = self.render_mix(true)?;
        let preview_path = PathBuf::from(&self.project.folder).join(PREVIEW_FILE_NAME);
        write_preview_wav(&preview_path, &rendered)?;
        let duration_ms =
            crate::audio::wav::duration_ms(rendered.len(), PROJECT_SAMPLE_RATE_HZ);
        let kept = self.kept();
        Ok(PreviewPayload {
            preview_path: preview_path.to_string_lossy().to_string(),
            duration_ms,
            words: timed_words(&self.project.words, &kept),
        })
    }

    pub fn render_original_preview(&self) -> EngineResult<PreviewPayload> {
        let rendered = self.render_mix_with_options(true, false)?;
        let preview_path = PathBuf::from(&self.project.folder).join("preview-original.wav");
        write_preview_wav(&preview_path, &rendered)?;
        let duration_ms =
            crate::audio::wav::duration_ms(rendered.len(), PROJECT_SAMPLE_RATE_HZ);
        let kept = self.kept();
        Ok(PreviewPayload {
            preview_path: preview_path.to_string_lossy().to_string(),
            duration_ms,
            words: timed_words(&self.project.words, &kept),
        })
    }

    pub fn export(&self, request: &ExportRequest) -> EngineResult<()> {
        let rendered = self.render_mix(true)?;
        export_project(&self.project, &rendered, request)
    }

    pub fn review_state(&self) -> ReviewState {
        ReviewState {
            fillers: self
                .project
                .words
                .iter()
                .filter(|word| word.is_filler && !word.is_cut)
                .cloned()
                .collect(),
            pauses: pause_candidates(&self.project.words)
                .into_iter()
                .filter(|pause| {
                    !self
                        .project
                        .accepted_pauses
                        .iter()
                        .any(|accepted| accepted.id == pause.id)
                })
                .collect(),
            glossary: suggestions(&self.project.words, &self.project.glossary),
        }
    }

    fn render_mix(&self, apply_loudness: bool) -> EngineResult<Vec<i16>> {
        self.render_mix_with_options(apply_loudness, true)
    }

    fn render_mix_with_options(
        &self,
        apply_loudness: bool,
        apply_denoise: bool,
    ) -> EngineResult<Vec<i16>> {
        let mut track_pcm = Vec::new();
        let mut offsets = Vec::new();
        for track in &self.project.tracks {
            let (_, samples) = read_wav_mono(Path::new(&track.working_wav_path))?;
            let processed = if apply_denoise && track.denoise_enabled {
                denoise_mono(&samples, track.denoise_strength)
            } else {
                samples
            };
            track_pcm.push(processed);
            offsets.push(track.offset_ms);
        }
        let mixed = mix_tracks(&track_pcm, &offsets, PROJECT_SAMPLE_RATE_HZ);
        let duration_ms = crate::audio::wav::duration_ms(mixed.len(), PROJECT_SAMPLE_RATE_HZ);
        let kept = kept_ranges(
            &self.project.words,
            &self.accepted_pauses(),
            duration_ms.max(self.declared_duration_ms()),
        );
        let edited = render_kept_audio(&mixed, &kept, PROJECT_SAMPLE_RATE_HZ);
        if apply_loudness {
            normalize_to_target(&edited, PROJECT_SAMPLE_RATE_HZ, self.project.loudness_lufs)
        } else {
            Ok(edited)
        }
    }

    fn kept(&self) -> Vec<crate::timeline::TimeRange> {
        let duration_ms = self.declared_duration_ms();
        kept_ranges(&self.project.words, &self.accepted_pauses(), duration_ms)
    }

    fn accepted_pauses(&self) -> Vec<crate::models::PauseCandidate> {
        resolve_accepted_pauses(&self.project.words, &self.project.accepted_pauses)
    }

    fn declared_duration_ms(&self) -> u32 {
        let tracks = self
            .project
            .tracks
            .iter()
            .map(|track| (track.duration_ms, track.offset_ms))
            .collect::<Vec<_>>();
        project_duration_ms(&tracks)
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.project.clone());
        if self.undo_stack.len() > UNDO_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewState {
    pub fillers: Vec<crate::models::Word>,
    pub pauses: Vec<crate::models::PauseCandidate>,
    pub glossary: Vec<crate::models::GlossarySuggestion>,
}

fn write_preview_wav(path: &Path, samples: &[i16]) -> EngineResult<()> {
    let temporary = path.with_extension("wav.part");
    write_wav_mono_i16(&temporary, PROJECT_SAMPLE_RATE_HZ, samples)?;
    std::fs::rename(&temporary, path)?;
    Ok(())
}

fn apply_command(project: &mut Project, command: EditCommand) -> EngineResult<()> {
    match command {
        EditCommand::CutWords { word_ids } | EditCommand::AcceptFillers { word_ids } => {
            set_cut(project, &word_ids, true);
        }
        EditCommand::RestoreWords { word_ids } => set_cut(project, &word_ids, false),
        EditCommand::CorrectWord { word_id, text } | EditCommand::ApplyGlossary { word_id, text } => {
            correct_word(project, &word_id, text)?;
        }
        EditCommand::RenameSpeaker { speaker_id, name } => {
            rename_speaker(project, &speaker_id, name)?;
        }
        EditCommand::ReassignWords {
            word_ids,
            speaker_id,
        } => reassign_words(project, &word_ids, &speaker_id)?,
        EditCommand::ShiftTrack {
            track_id,
            offset_ms,
        } => shift_track(project, &track_id, offset_ms)?,
        EditCommand::SetDenoise {
            track_id,
            enabled,
            strength,
        } => set_denoise(project, &track_id, enabled, strength)?,
        EditCommand::SetGlossary { terms } => {
            project.glossary = terms
                .into_iter()
                .map(|term| term.trim().to_string())
                .filter(|term| !term.is_empty())
                .collect();
        }
        EditCommand::SetLoudness { lufs } => {
            project.loudness_lufs = lufs.clamp(-24.0, -9.0);
        }
        EditCommand::AcceptPauses { pauses } => {
            for pause in pauses {
                let already_accepted = project
                    .accepted_pauses
                    .iter()
                    .any(|accepted| accepted.id == pause.id);
                if !already_accepted {
                    project.accepted_pauses.push(pause);
                }
            }
        }
    }
    Ok(())
}

fn set_cut(project: &mut Project, word_ids: &[String], is_cut: bool) {
    for word in &mut project.words {
        if word_ids.contains(&word.id) {
            word.is_cut = is_cut;
        }
    }
}

fn correct_word(project: &mut Project, word_id: &str, text: String) -> EngineResult<()> {
    let word = project
        .words
        .iter_mut()
        .find(|word| word.id == word_id)
        .ok_or_else(|| EngineError::message("That word is no longer in the transcript."))?;
    word.text = text;
    Ok(())
}

fn rename_speaker(project: &mut Project, speaker_id: &str, name: String) -> EngineResult<()> {
    let speaker = project
        .speakers
        .iter_mut()
        .find(|speaker| speaker.id == speaker_id)
        .ok_or_else(|| EngineError::message("That speaker is not in this project."))?;
    speaker.name = name;
    Ok(())
}

fn reassign_words(project: &mut Project, word_ids: &[String], speaker_id: &str) -> EngineResult<()> {
    if !project.speakers.iter().any(|speaker| speaker.id == speaker_id) {
        return Err(EngineError::message("That speaker is not in this project."));
    }
    for word in &mut project.words {
        if word_ids.contains(&word.id) {
            word.speaker_id = speaker_id.to_string();
        }
    }
    Ok(())
}

fn shift_track(project: &mut Project, track_id: &str, offset_ms: i32) -> EngineResult<()> {
    let track = project
        .tracks
        .iter_mut()
        .find(|track| track.id == track_id)
        .ok_or_else(|| EngineError::message("That track is not in this project."))?;
    let previous_offset_ms = track.offset_ms;
    track.offset_ms = offset_ms;
    let speaker_id = track.speaker_id.clone();
    for word in &mut project.words {
        if word.speaker_id == speaker_id {
            word.apply_track_offset(previous_offset_ms, offset_ms);
        }
    }
    Ok(())
}

fn set_denoise(
    project: &mut Project,
    track_id: &str,
    enabled: bool,
    strength: f32,
) -> EngineResult<()> {
    let track = project
        .tracks
        .iter_mut()
        .find(|track| track.id == track_id)
        .ok_or_else(|| EngineError::message("That track is not in this project."))?;
    track.denoise_enabled = enabled;
    track.denoise_strength = strength.clamp(0.0, 1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Session;
    use crate::models::{EditCommand, ExportRequest};
    use crate::sample_store::open_sample;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn sample_edit_cut_pause_glossary_and_export_stay_consistent() {
        let _guard = crate::test_sync::ENV_LOCK.lock().expect("session test lock");
        let projects = std::env::temp_dir().join("cutterance-session-sample-test");
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
        let _ = fs::remove_dir_all(&projects);
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", &samples);
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &projects);
        }

        let project = open_sample("solo-first-cut", None).expect("open sample");
        let mut session = Session::new(project);
        let before = session.render_preview().expect("preview");
        assert!(before.duration_ms > 20_000);

        let filler_ids: Vec<String> = session
            .review_state()
            .fillers
            .iter()
            .map(|word| word.id.clone())
            .collect();
        assert!(!filler_ids.is_empty());
        session
            .apply(EditCommand::AcceptFillers {
                word_ids: filler_ids,
            })
            .expect("cut fillers");

        let pauses = session.review_state().pauses.clone();
        assert!(!pauses.is_empty());
        session
            .apply(EditCommand::AcceptPauses { pauses })
            .expect("cut pause");

        let suggestion = session
            .review_state()
            .glossary
            .into_iter()
            .next()
            .expect("name suggestion");
        session
            .apply(EditCommand::ApplyGlossary {
                word_id: suggestion.word_id,
                text: suggestion.suggested_text,
            })
            .expect("apply glossary");

        let after = session.render_preview().expect("edited preview");
        assert!(after.duration_ms < before.duration_ms);
        assert!(session.project.words.iter().any(|word| word.text.starts_with("Cutterance")));

        let export_dir = projects.join("export");
        fs::create_dir_all(&export_dir).expect("export dir");
        let wav = export_dir.join("sample.wav");
        let srt = export_dir.join("sample.srt");
        session
            .export(&ExportRequest {
                wav_path: Some(wav.to_string_lossy().to_string()),
                mp3_path: None,
                srt_path: Some(srt.to_string_lossy().to_string()),
                vtt_path: None,
            })
            .expect("export");
        let captions = fs::read_to_string(&srt).expect("srt");
        assert!(captions.contains("Cutterance"));
        assert!(!captions.to_lowercase().contains(" um"));
        assert!(wav.exists());
    }

    #[test]
    fn shifting_a_track_back_restores_the_original_word_times() {
        let _guard = crate::test_sync::ENV_LOCK.lock().expect("session test lock");
        let projects = std::env::temp_dir().join("cutterance-session-shift-test");
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
        let _ = fs::remove_dir_all(&projects);
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", &samples);
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &projects);
        }

        let project = open_sample("solo-first-cut", None).expect("open sample");
        let track_id = project.tracks[0].id.clone();
        let original_start = project.words[0].start_ms;
        let mut session = Session::new(project);
        session
            .apply(EditCommand::ShiftTrack {
                track_id: track_id.clone(),
                offset_ms: -400,
            })
            .expect("shift earlier");
        session
            .apply(EditCommand::ShiftTrack {
                track_id,
                offset_ms: 0,
            })
            .expect("shift back");
        assert_eq!(session.project.words[0].start_ms, original_start);
        assert_eq!(session.project.tracks[0].offset_ms, 0);
    }

    #[test]
    fn reopening_a_saved_project_keeps_the_last_cut() {
        let _guard = crate::test_sync::ENV_LOCK.lock().expect("session test lock");
        let projects = std::env::temp_dir().join("cutterance-session-reopen-test");
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
        let _ = fs::remove_dir_all(&projects);
        unsafe {
            std::env::set_var("CUTTERANCE_SAMPLES_DIR", &samples);
            std::env::set_var("CUTTERANCE_PROJECTS_DIR", &projects);
        }

        let project = open_sample("solo-first-cut", None).expect("open sample");
        let folder = project.folder.clone();
        let filler_id = project
            .words
            .iter()
            .find(|word| word.is_filler)
            .expect("filler")
            .id
            .clone();
        let mut session = Session::new(project);
        session
            .apply(EditCommand::AcceptFillers {
                word_ids: vec![filler_id.clone()],
            })
            .expect("cut filler");

        let reopened = crate::project_store::load_project(std::path::Path::new(&folder))
            .expect("reopen saved project");
        assert!(reopened
            .words
            .iter()
            .any(|word| word.id == filler_id && word.is_cut));
    }
}

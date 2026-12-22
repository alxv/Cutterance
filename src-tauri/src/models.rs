use serde::{Deserialize, Serialize};

pub const PROJECT_SAMPLE_RATE_HZ: u32 = 48_000;
pub const WHISPER_SAMPLE_RATE_HZ: u32 = 16_000;
pub const MAX_TRACK_COUNT: usize = 4;
pub const CROSSFADE_MS: u32 = 8;
pub const LONG_PAUSE_MS: u32 = 700;
pub const DEFAULT_LOUDNESS_LUFS: f32 = -16.0;
pub const AUTOSAVE_FILE_NAME: &str = "project.json";
pub const PREVIEW_FILE_NAME: &str = "preview.wav";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub tracks: Vec<Track>,
    pub speakers: Vec<Speaker>,
    pub words: Vec<Word>,
    pub glossary: Vec<String>,
    #[serde(default)]
    pub accepted_pauses: Vec<PauseCandidate>,
    pub loudness_lufs: f32,
    pub transcription_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub speaker_id: String,
    pub source_path: String,
    pub working_wav_path: String,
    pub offset_ms: i32,
    pub denoise_enabled: bool,
    pub denoise_strength: f32,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Speaker {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub id: String,
    pub text: String,
    pub original_text: String,
    pub start_ms: u32,
    pub end_ms: u32,
    #[serde(default)]
    pub source_start_ms: u32,
    #[serde(default)]
    pub source_end_ms: u32,
    pub speaker_id: String,
    pub is_cut: bool,
    pub is_filler: bool,
}

impl Word {
    pub fn hydrate_source_times(&mut self, offset_ms: i32) {
        if self.source_end_ms == 0 && self.end_ms > 0 {
            self.source_start_ms = unshift_ms(self.start_ms, offset_ms);
            self.source_end_ms = unshift_ms(self.end_ms, offset_ms).max(self.source_start_ms + 20);
        }
    }

    pub fn apply_track_offset(&mut self, previous_offset_ms: i32, offset_ms: i32) {
        self.hydrate_source_times(previous_offset_ms);
        self.start_ms = shift_ms(self.source_start_ms, offset_ms);
        self.end_ms = shift_ms(self.source_end_ms, offset_ms).max(self.start_ms);
    }
}

pub fn shift_ms(time_ms: u32, offset_ms: i32) -> u32 {
    if offset_ms >= 0 {
        time_ms.saturating_add(offset_ms as u32)
    } else {
        time_ms.saturating_sub(offset_ms.unsigned_abs())
    }
}

pub fn unshift_ms(time_ms: u32, offset_ms: i32) -> u32 {
    shift_ms(time_ms, offset_ms.saturating_neg())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PauseCandidate {
    pub id: String,
    pub start_ms: u32,
    pub end_ms: u32,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlossarySuggestion {
    pub word_id: String,
    pub current_text: String,
    pub suggested_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewPayload {
    pub preview_path: String,
    pub duration_ms: u32,
    pub words: Vec<TimedWord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimedWord {
    pub id: String,
    pub edited_start_ms: u32,
    pub edited_end_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub is_installed: bool,
    pub model_path: String,
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub stage: String,
    pub completed: u32,
    pub total: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProjectRequest {
    pub name: String,
    pub source_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SampleSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub speaker_count: u32,
    pub try_this: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub name: String,
    pub folder: String,
    pub folder_name: String,
    pub modified_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SampleRecording {
    pub id: String,
    pub name: String,
    pub group: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub wav_path: Option<String>,
    pub mp3_path: Option<String>,
    pub srt_path: Option<String>,
    pub vtt_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EditCommand {
    #[serde(rename_all = "camelCase")]
    CutWords { word_ids: Vec<String> },
    #[serde(rename_all = "camelCase")]
    RestoreWords { word_ids: Vec<String> },
    #[serde(rename_all = "camelCase")]
    CorrectWord { word_id: String, text: String },
    #[serde(rename_all = "camelCase")]
    RenameSpeaker { speaker_id: String, name: String },
    #[serde(rename_all = "camelCase")]
    ReassignWords { word_ids: Vec<String>, speaker_id: String },
    #[serde(rename_all = "camelCase")]
    ShiftTrack { track_id: String, offset_ms: i32 },
    #[serde(rename_all = "camelCase")]
    SetDenoise {
        track_id: String,
        enabled: bool,
        strength: f32,
    },
    SetGlossary { terms: Vec<String> },
    #[serde(rename_all = "camelCase")]
    ApplyGlossary { word_id: String, text: String },
    SetLoudness { lufs: f32 },
    #[serde(rename_all = "camelCase")]
    AcceptFillers { word_ids: Vec<String> },
    AcceptPauses { pauses: Vec<PauseCandidate> },
}

#[cfg(test)]
mod tests {
    use super::EditCommand;

    #[test]
    fn edit_commands_accept_the_camel_case_fields_sent_by_the_editor() {
        let cut: EditCommand =
            serde_json::from_str(r#"{"type":"cutWords","wordIds":["w1"]}"#).expect("cut");
        assert!(matches!(cut, EditCommand::CutWords { word_ids } if word_ids == ["w1"]));

        let fillers: EditCommand =
            serde_json::from_str(r#"{"type":"acceptFillers","wordIds":["um"]}"#).expect("fillers");
        assert!(matches!(fillers, EditCommand::AcceptFillers { .. }));

        let glossary: EditCommand = serde_json::from_str(
            r#"{"type":"applyGlossary","wordId":"w2","text":"Cutterance."}"#,
        )
        .expect("glossary");
        assert!(matches!(
            glossary,
            EditCommand::ApplyGlossary { word_id, text }
                if word_id == "w2" && text == "Cutterance."
        ));

        let shift: EditCommand =
            serde_json::from_str(r#"{"type":"shiftTrack","trackId":"t1","offsetMs":40}"#)
                .expect("shift");
        assert!(matches!(shift, EditCommand::ShiftTrack { offset_ms: 40, .. }));
    }
}

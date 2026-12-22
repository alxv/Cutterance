use crate::audio::wav::write_wav_mono_i16;
use crate::error::{EngineError, EngineResult};
use crate::models::{ExportRequest, PROJECT_SAMPLE_RATE_HZ, Project, Word};
use crate::timeline::{kept_ranges, original_to_edited_ms, project_duration_ms};
use shine_rs::mp3_encoder::{encode_pcm_to_mp3, Mp3EncoderConfig, StereoMode};
use std::fs;
use std::path::{Path, PathBuf};

pub fn export_project(project: &Project, rendered: &[i16], request: &ExportRequest) -> EngineResult<()> {
    if let Some(path) = &request.wav_path {
        atomic_write_bytes(Path::new(path), |temp| {
            write_wav_mono_i16(temp, PROJECT_SAMPLE_RATE_HZ, rendered)
        })?;
    }
    if let Some(path) = &request.mp3_path {
        atomic_write_bytes(Path::new(path), |temp| write_mp3(temp, rendered))?;
    }
    if let Some(path) = &request.srt_path {
        atomic_write_text(Path::new(path), &captions_srt(project))?;
    }
    if let Some(path) = &request.vtt_path {
        atomic_write_text(Path::new(path), &captions_vtt(project))?;
    }
    Ok(())
}

fn write_mp3(path: &Path, samples: &[i16]) -> EngineResult<()> {
    let config = Mp3EncoderConfig::new()
        .sample_rate(PROJECT_SAMPLE_RATE_HZ)
        .bitrate(128)
        .channels(1)
        .stereo_mode(StereoMode::Mono);
    let bytes = encode_pcm_to_mp3(config, samples)
        .map_err(|error| EngineError::Export(format!("MP3 encode failed: {error}")))?;
    fs::write(path, bytes)?;
    Ok(())
}

pub fn captions_srt(project: &Project) -> String {
    let cues = caption_cues(project);
    let mut output = String::new();
    for (index, cue) in cues.iter().enumerate() {
        output.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            format_srt_time(cue.start_ms),
            format_srt_time(cue.end_ms),
            cue.text
        ));
    }
    output
}

pub fn captions_vtt(project: &Project) -> String {
    let mut output = String::from("WEBVTT\n\n");
    for cue in caption_cues(project) {
        output.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_vtt_time(cue.start_ms),
            format_vtt_time(cue.end_ms),
            cue.text
        ));
    }
    output
}

struct Cue {
    start_ms: u32,
    end_ms: u32,
    text: String,
}

fn caption_cues(project: &Project) -> Vec<Cue> {
    let duration_ms = project_duration_ms(
        &project
            .tracks
            .iter()
            .map(|track| (track.duration_ms, track.offset_ms))
            .collect::<Vec<_>>(),
    )
    .max(
        project
            .words
            .iter()
            .map(|word| word.end_ms)
            .max()
            .unwrap_or(0),
    );
    let accepted = crate::fillers::resolve_accepted_pauses(&project.words, &project.accepted_pauses);
    let kept = kept_ranges(&project.words, &accepted, duration_ms);
    let kept_words: Vec<&Word> = project.words.iter().filter(|word| !word.is_cut).collect();
    let mut cues = Vec::new();
    let mut current: Vec<CueWord> = Vec::new();
    for word in kept_words {
        let timed = CueWord {
            text: word.text.as_str(),
            start_ms: original_to_edited_ms(word.start_ms, &kept),
            end_ms: original_to_edited_ms(word.end_ms, &kept),
        };
        let should_break = current
            .last()
            .is_some_and(|previous| timed.start_ms.saturating_sub(previous.end_ms) > 800)
            || current.len() >= 12;
        if should_break && !current.is_empty() {
            cues.push(cue_from_words(&current));
            current.clear();
        }
        current.push(timed);
    }
    if !current.is_empty() {
        cues.push(cue_from_words(&current));
    }
    cues
}

struct CueWord<'a> {
    text: &'a str,
    start_ms: u32,
    end_ms: u32,
}

fn cue_from_words(words: &[CueWord<'_>]) -> Cue {
    Cue {
        start_ms: words.first().map(|word| word.start_ms).unwrap_or(0),
        end_ms: words.last().map(|word| word.end_ms).unwrap_or(0),
        text: words
            .iter()
            .map(|word| word.text)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn format_srt_time(time_ms: u32) -> String {
    format_caption_time(time_ms, ',')
}

fn format_vtt_time(time_ms: u32) -> String {
    format_caption_time(time_ms, '.')
}

fn format_caption_time(time_ms: u32, separator: char) -> String {
    let hours = time_ms / 3_600_000;
    let minutes = (time_ms % 3_600_000) / 60_000;
    let seconds = (time_ms % 60_000) / 1000;
    let millis = time_ms % 1000;
    format!("{hours:02}:{minutes:02}:{seconds:02}{separator}{millis:03}")
}

fn atomic_write_text(path: &Path, contents: &str) -> EngineResult<()> {
    atomic_write_bytes(path, |temp| {
        fs::write(temp, contents)?;
        Ok(())
    })
}

fn atomic_write_bytes<F>(path: &Path, writer: F) -> EngineResult<()>
where
    F: FnOnce(&Path) -> EngineResult<()>,
{
    let temporary = temporary_path(path);
    if let Err(error) = writer(&temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        EngineError::Export(format!("Could not finish writing {}: {error}", path.display()))
    })?;
    Ok(())
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut temporary = path.to_path_buf();
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("export");
    temporary.set_file_name(format!(".{file_name}.part"));
    temporary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Project, Speaker, Word};

    #[test]
    fn failed_export_does_not_leave_the_final_name() {
        let dir = std::env::temp_dir().join("cutterance-export-test");
        let _ = fs::create_dir_all(&dir);
        let target = dir.join("episode.wav");
        let _ = fs::remove_file(&target);
        let result = atomic_write_bytes(&target, |_| Err(EngineError::Export("boom".into())));
        assert!(result.is_err());
        assert!(!target.exists());
    }

    #[test]
    fn captions_skip_cut_words() {
        let project = Project {
            id: "p".into(),
            name: "Demo".into(),
            folder: ".".into(),
            tracks: vec![],
            speakers: vec![Speaker {
                id: "s1".into(),
                name: "Host".into(),
            }],
            words: vec![
                Word {
                    id: "1".into(),
                    text: "Hello".into(),
                    original_text: "Hello".into(),
                    start_ms: 0,
                    end_ms: 200,
                    source_start_ms: 0,
                    source_end_ms: 200,
                    speaker_id: "s1".into(),
                    is_cut: false,
                    is_filler: false,
                },
                Word {
                    id: "2".into(),
                    text: "um".into(),
                    original_text: "um".into(),
                    start_ms: 200,
                    end_ms: 300,
                    source_start_ms: 200,
                    source_end_ms: 300,
                    speaker_id: "s1".into(),
                    is_cut: true,
                    is_filler: true,
                },
            ],
            glossary: vec![],
            accepted_pauses: vec![],
            loudness_lufs: -16.0,
            transcription_complete: true,
        };
        let srt = captions_srt(&project);
        assert!(srt.contains("Hello"));
        assert!(!srt.contains("um"));
    }

    #[test]
    fn captions_use_edited_times_after_a_cut() {
        let project = Project {
            id: "p".into(),
            name: "Demo".into(),
            folder: ".".into(),
            tracks: vec![],
            speakers: vec![Speaker {
                id: "s1".into(),
                name: "Host".into(),
            }],
            words: vec![
                Word {
                    id: "1".into(),
                    text: "Hello".into(),
                    original_text: "Hello".into(),
                    start_ms: 0,
                    end_ms: 200,
                    source_start_ms: 0,
                    source_end_ms: 200,
                    speaker_id: "s1".into(),
                    is_cut: false,
                    is_filler: false,
                },
                Word {
                    id: "2".into(),
                    text: "um".into(),
                    original_text: "um".into(),
                    start_ms: 200,
                    end_ms: 500,
                    source_start_ms: 200,
                    source_end_ms: 500,
                    speaker_id: "s1".into(),
                    is_cut: true,
                    is_filler: true,
                },
                Word {
                    id: "3".into(),
                    text: "world".into(),
                    original_text: "world".into(),
                    start_ms: 500,
                    end_ms: 800,
                    source_start_ms: 500,
                    source_end_ms: 800,
                    speaker_id: "s1".into(),
                    is_cut: false,
                    is_filler: false,
                },
            ],
            glossary: vec![],
            accepted_pauses: vec![],
            loudness_lufs: -16.0,
            transcription_complete: true,
        };
        let srt = captions_srt(&project);
        assert!(srt.contains("Hello world"));
        assert!(srt.contains("00:00:00,000 --> 00:00:00,500"));
        assert!(!srt.contains("00:00:00,500 --> 00:00:00,800"));
    }

    #[test]
    fn mp3_export_writes_a_file_for_working_audio() {
        let dir = std::env::temp_dir().join("cutterance-mp3-test");
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("episode.mp3");
        let _ = fs::remove_file(&path);
        write_mp3(&path, &vec![0i16; 48_000]).expect("mp3");
        assert!(path.exists());
        assert!(fs::metadata(&path).expect("mp3 size").len() > 0);
    }
}

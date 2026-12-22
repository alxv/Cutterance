use cutterance_lib::audio::decode_to_working_wav;
use cutterance_lib::audio::wav::{read_wav_mono, write_wav_mono_i16};
use cutterance_lib::fillers::mark_fillers;
use cutterance_lib::model_store::model_path;
use cutterance_lib::models::{
    DEFAULT_LOUDNESS_LUFS, LONG_PAUSE_MS, Project, Speaker, Track, Word,
};
use cutterance_lib::transcribe::{merge_track_words, transcribe_working_wav};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    samples: Vec<CatalogSample>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogSample {
    id: String,
    name: String,
    project_folder: String,
}

struct SampleBuild {
    id: &'static str,
    glossary: &'static [&'static str],
    speakers: &'static [SpeakerBuild],
}

struct SpeakerBuild {
    speaker_id: &'static str,
    speaker_name: &'static str,
    track_id: &'static str,
    working_name: &'static str,
    recording_name: &'static str,
}

const SAMPLE_BUILDS: &[SampleBuild] = &[
    SampleBuild {
        id: "solo-first-cut",
        glossary: &["Cutterance", "Maya Chen"],
        speakers: &[SpeakerBuild {
            speaker_id: "speaker-host",
            speaker_name: "Host",
            track_id: "track-host",
            working_name: "host.wav",
            recording_name: "solo-first-cut.wav",
        }],
    },
    SampleBuild {
        id: "interview-local-editing",
        glossary: &["Cutterance"],
        speakers: &[
            SpeakerBuild {
                speaker_id: "speaker-host",
                speaker_name: "Host",
                track_id: "track-host",
                working_name: "host.wav",
                recording_name: "interview-host.wav",
            },
            SpeakerBuild {
                speaker_id: "speaker-guest",
                speaker_name: "Guest",
                track_id: "track-guest",
                working_name: "guest.wav",
                recording_name: "interview-guest.wav",
            },
        ],
    },
];

fn main() {
    if let Err(error) = prepare_samples() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn prepare_samples() -> Result<(), String> {
    let samples_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples");
    let catalog: Catalog = serde_json::from_str(
        &fs::read_to_string(samples_root.join("catalog.json")).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let model = model_path().map_err(|error| error.to_string())?;
    let cancel = AtomicBool::new(false);

    for build in SAMPLE_BUILDS {
        let sample = catalog
            .samples
            .iter()
            .find(|sample| sample.id == build.id)
            .ok_or_else(|| format!("Catalog is missing {}.", build.id))?;
        write_sample_project(&samples_root, sample, build, &model, &cancel)?;
        println!("Prepared {}", sample.name);
    }
    Ok(())
}

fn write_sample_project(
    samples_root: &Path,
    sample: &CatalogSample,
    build: &SampleBuild,
    model: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let project_folder = samples_root.join(&sample.project_folder);
    let media_dir = project_folder.join("media");
    let recordings_dir = project_folder.join("recordings");
    fs::create_dir_all(&media_dir).map_err(|error| error.to_string())?;
    fs::create_dir_all(&recordings_dir).map_err(|error| error.to_string())?;

    let mut tracks = Vec::new();
    let mut speakers = Vec::new();
    let mut track_words = Vec::new();

    for speaker in build.speakers {
        let source = samples_root.join("recordings").join(speaker.recording_name);
        let bundled_source = recordings_dir.join(speaker.recording_name);
        fs::copy(&source, &bundled_source).map_err(|error| error.to_string())?;
        let working = media_dir.join(speaker.working_name);
        let duration =
            decode_to_working_wav(&bundled_source, &working).map_err(|error| error.to_string())?;
        let mut words = transcribe_speech_chunks(&working, model, speaker.speaker_id, cancel)?;
        tighten_words_around_silence(&working, &mut words)?;
        track_words.push(words);
        speakers.push(Speaker {
            id: speaker.speaker_id.to_string(),
            name: speaker.speaker_name.to_string(),
        });
        tracks.push(Track {
            id: speaker.track_id.to_string(),
            speaker_id: speaker.speaker_id.to_string(),
            source_path: format!("recordings/{}", speaker.recording_name),
            working_wav_path: format!("media/{}", speaker.working_name),
            offset_ms: 0,
            denoise_enabled: false,
            denoise_strength: 0.7,
            duration_ms: duration,
        });
    }

    let mut words = merge_track_words(track_words);
    mark_fillers(&mut words);
    polish_sample_transcript(&mut words);

    let project = Project {
        id: format!("sample-{}", sample.id),
        name: sample.name.clone(),
        folder: ".".to_string(),
        tracks,
        speakers,
        words,
        glossary: build.glossary.iter().map(|term| term.to_string()).collect(),
        accepted_pauses: Vec::new(),
        loudness_lufs: DEFAULT_LOUDNESS_LUFS,
        transcription_complete: true,
    };
    let json = serde_json::to_string_pretty(&project).map_err(|error| error.to_string())?;
    fs::write(project_folder.join("project.json"), json).map_err(|error| error.to_string())?;
    Ok(())
}

fn transcribe_speech_chunks(
    wav_path: &Path,
    model: &Path,
    speaker_id: &str,
    cancel: &AtomicBool,
) -> Result<Vec<Word>, String> {
    let (sample_rate_hz, samples) = read_wav_mono(wav_path).map_err(|error| error.to_string())?;
    let duration_ms =
        ((samples.len() as u64) * 1000 / u64::from(sample_rate_hz.max(1))) as u32;
    let speech_ranges = speech_ranges(duration_ms, &silent_ranges(&samples, sample_rate_hz));
    if speech_ranges.len() <= 1 {
        return transcribe_working_wav(wav_path, model, speaker_id, 0, cancel, |_, _| {})
            .map_err(|error| error.to_string());
    }

    let mut words = Vec::new();
    for (index, (start_ms, end_ms)) in speech_ranges.iter().enumerate() {
        let chunk_path = wav_path.with_file_name(format!("chunk-{index}.wav"));
        let start = ms_to_samples(*start_ms, sample_rate_hz).min(samples.len());
        let end = ms_to_samples(*end_ms, sample_rate_hz).min(samples.len());
        write_wav_mono_i16(&chunk_path, sample_rate_hz, &samples[start..end])
            .map_err(|error| error.to_string())?;
        let mut chunk_words =
            transcribe_working_wav(&chunk_path, model, speaker_id, 0, cancel, |_, _| {})
                .map_err(|error| error.to_string())?;
        let _ = fs::remove_file(&chunk_path);
        for word in &mut chunk_words {
            word.start_ms = word.start_ms.saturating_add(*start_ms);
            word.end_ms = word.end_ms.saturating_add(*start_ms);
        }
        words.append(&mut chunk_words);
    }
    Ok(words)
}

fn speech_ranges(duration_ms: u32, silences: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut ranges = Vec::new();
    let mut cursor = 0;
    for (start_ms, end_ms) in silences {
        if *start_ms > cursor {
            ranges.push((cursor, *start_ms));
        }
        cursor = *end_ms;
    }
    if cursor < duration_ms {
        ranges.push((cursor, duration_ms));
    }
    ranges
}

fn ms_to_samples(time_ms: u32, sample_rate_hz: u32) -> usize {
    ((u64::from(time_ms) * u64::from(sample_rate_hz)) / 1000) as usize
}

fn tighten_words_around_silence(wav_path: &Path, words: &mut Vec<Word>) -> Result<(), String> {
    let (sample_rate_hz, samples) = read_wav_mono(wav_path).map_err(|error| error.to_string())?;
    let silences = silent_ranges(&samples, sample_rate_hz);
    for word in words.iter_mut() {
        for silence in &silences {
            if word.start_ms < silence.1 && word.end_ms > silence.0 {
                if word.start_ms < silence.0 {
                    word.end_ms = word.end_ms.min(silence.0);
                }
                if word.end_ms > silence.1 {
                    word.start_ms = word.start_ms.max(silence.1);
                }
            }
        }
        if word.end_ms <= word.start_ms {
            word.end_ms = word.start_ms + 20;
        }
    }
    words.retain(|word| {
        let midpoint = word.start_ms + (word.end_ms.saturating_sub(word.start_ms) / 2);
        !silences
            .iter()
            .any(|silence| midpoint >= silence.0 && midpoint < silence.1)
    });
    Ok(())
}

fn silent_ranges(samples: &[i16], sample_rate_hz: u32) -> Vec<(u32, u32)> {
    let window = ((sample_rate_hz as usize) / 50).max(1);
    let mut ranges = Vec::new();
    let mut run_start = None;
    for (index, chunk) in samples.chunks(window).enumerate() {
        let peak = chunk.iter().map(|sample| sample.abs()).max().unwrap_or(0);
        let time_ms = ((index * window) as u64 * 1000 / u64::from(sample_rate_hz)) as u32;
        if peak < 400 {
            if run_start.is_none() {
                run_start = Some(time_ms);
            }
            continue;
        }
        if let Some(start_ms) = run_start.take()
            && time_ms.saturating_sub(start_ms) >= LONG_PAUSE_MS
        {
            ranges.push((start_ms, time_ms));
        }
    }
    if let Some(start_ms) = run_start {
        let end_ms = ((samples.len() as u64) * 1000 / u64::from(sample_rate_hz.max(1))) as u32;
        if end_ms.saturating_sub(start_ms) >= LONG_PAUSE_MS {
            ranges.push((start_ms, end_ms));
        }
    }
    ranges
}

fn polish_sample_transcript(words: &mut [Word]) {
    for word in words.iter_mut() {
        let token = normalize(&word.text);
        if token == "myjyochin" || token == "myjyachin" {
            word.text = "Maya Chen".to_string();
            word.original_text = word.text.clone();
        }
        if word.text.starts_with("Cutterance'") || word.text.starts_with("cutterence'") {
            word.text = "Cutterance".to_string();
            word.original_text = word.text.clone();
        }
    }

    let product_indexes: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, word)| is_product_name(&word.text))
        .map(|(index, _)| index)
        .collect();
    if let Some(first) = product_indexes.first().copied() {
        words[first].text = restore_product_name(&words[first].text);
        words[first].original_text = words[first].text.clone();
    }
    if let Some(last) = product_indexes.last().copied()
        && product_indexes.len() > 1
    {
        words[last].text = preserve_case_misspelling(&words[last].text);
        words[last].original_text = words[last].text.clone();
    } else if product_indexes.len() == 1 {
        let index = product_indexes[0];
        words[index].text = preserve_case_misspelling(&words[index].text);
        words[index].original_text = words[index].text.clone();
    }
}

fn restore_product_name(text: &str) -> String {
    let trailing: String = text
        .chars()
        .rev()
        .take_while(|character| !character.is_alphanumeric())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("Cutterance{trailing}")
}

fn preserve_case_misspelling(text: &str) -> String {
    let trailing: String = text
        .chars()
        .rev()
        .take_while(|character| !character.is_alphanumeric())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("Cuttrance{trailing}")
}

fn is_product_name(text: &str) -> bool {
    matches!(
        normalize(text).as_str(),
        "cutterance" | "cuttrance" | "cutterence"
    )
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

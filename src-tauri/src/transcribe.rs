use crate::audio::resample::resample_linear;
use crate::audio::wav::{i16_to_f32, read_wav_mono};
use crate::error::{EngineError, EngineResult};
use crate::fillers::mark_fillers;
use crate::models::{shift_ms, WHISPER_SAMPLE_RATE_HZ, Word};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters,
};

const CHUNK_MS: u32 = 30_000;

pub fn transcribe_working_wav<F>(
    wav_path: &Path,
    model_path: &Path,
    speaker_id: &str,
    offset_ms: i32,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> EngineResult<Vec<Word>>
where
    F: FnMut(u32, u32),
{
    if !model_path.exists() {
        return Err(EngineError::ModelMissing);
    }
    let (sample_rate_hz, pcm) = read_wav_mono(wav_path)?;
    let floats: Vec<f32> = pcm.into_iter().map(i16_to_f32).collect();
    let samples_16k = resample_linear(&floats, sample_rate_hz, WHISPER_SAMPLE_RATE_HZ);
    let context = WhisperContext::new_with_params(
        model_path
            .to_str()
            .ok_or_else(|| EngineError::message("The model path is not valid UTF-8."))?,
        WhisperContextParameters::default(),
    )
    .map_err(|error| EngineError::message(format!("Could not load the speech model: {error}")))?;

    let chunk_samples = ((WHISPER_SAMPLE_RATE_HZ as u64) * u64::from(CHUNK_MS) / 1000) as usize;
    let total_chunks = samples_16k.len().div_ceil(chunk_samples).max(1) as u32;
    let mut words = Vec::new();

    for (chunk_index, chunk) in samples_16k.chunks(chunk_samples).enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err(EngineError::Cancelled);
        }
        let chunk_offset_ms = (chunk_index as u32) * CHUNK_MS;
        let mut chunk_words = transcribe_chunk(&context, chunk, speaker_id, chunk_offset_ms)?;
        words.append(&mut chunk_words);
        on_progress((chunk_index as u32) + 1, total_chunks);
    }

    apply_offset(&mut words, offset_ms);
    mark_fillers(&mut words);
    Ok(words)
}

fn transcribe_chunk(
    context: &WhisperContext,
    samples: &[f32],
    speaker_id: &str,
    chunk_offset_ms: u32,
) -> EngineResult<Vec<Word>> {
    let mut state = context
        .create_state()
        .map_err(|error| EngineError::message(format!("Could not start transcription: {error}")))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("en"));
    params.set_translate(false);
    params.set_token_timestamps(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);

    state
        .full(params, samples)
        .map_err(|error| EngineError::message(format!("Transcription failed: {error}")))?;

    let mut words = Vec::new();
    for segment in state.as_iter() {
        words.extend(words_from_segment(&segment, speaker_id, chunk_offset_ms));
    }
    Ok(words)
}

fn words_from_segment(
    segment: &whisper_rs::WhisperSegment<'_>,
    speaker_id: &str,
    chunk_offset_ms: u32,
) -> Vec<Word> {
    let mut words = Vec::new();
    let mut current_text = String::new();
    let mut current_start = centiseconds_to_ms(segment.start_timestamp()) + chunk_offset_ms;
    let mut current_end = current_start;

    for token_index in 0..segment.n_tokens() {
        let Some(token) = segment.get_token(token_index) else {
            continue;
        };
        let token_text = token.to_str_lossy().unwrap_or_default();
        if is_special_token(&token_text) {
            continue;
        }
        let data = token.token_data();
        let start_ms = token_time_ms(data.t0, data.t_dtw, segment.start_timestamp()) + chunk_offset_ms;
        let end_ms = token_time_ms(data.t1, data.t_dtw, segment.end_timestamp()) + chunk_offset_ms;
        let starts_new_word = token_text.starts_with(' ') || current_text.is_empty();
        if starts_new_word && !current_text.trim().is_empty() {
            words.push(make_word(&current_text, current_start, current_end, speaker_id));
            current_text.clear();
            current_start = start_ms;
        }
        if current_text.is_empty() {
            current_start = start_ms;
        }
        current_text.push_str(token_text.trim_start());
        current_end = end_ms.max(current_start + 20);
    }

    if !current_text.trim().is_empty() {
        words.push(make_word(&current_text, current_start, current_end, speaker_id));
    }
    words
}

fn make_word(text: &str, start_ms: u32, end_ms: u32, speaker_id: &str) -> Word {
    let cleaned = text.trim().to_string();
    Word {
        id: Uuid::new_v4().to_string(),
        original_text: cleaned.clone(),
        text: cleaned,
        start_ms,
        end_ms: end_ms.max(start_ms + 20),
        source_start_ms: start_ms,
        source_end_ms: end_ms.max(start_ms + 20),
        speaker_id: speaker_id.to_string(),
        is_cut: false,
        is_filler: false,
    }
}

fn token_time_ms(primary: i64, dtw: i64, fallback: i64) -> u32 {
    let value = if primary >= 0 {
        primary
    } else if dtw >= 0 {
        dtw
    } else {
        fallback
    };
    centiseconds_to_ms(value)
}

fn centiseconds_to_ms(value: i64) -> u32 {
    (value.max(0) as u32).saturating_mul(10)
}

fn is_special_token(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with("<|") || trimmed.starts_with('[')
}

fn apply_offset(words: &mut [Word], offset_ms: i32) {
    if offset_ms == 0 {
        return;
    }
    for word in words {
        word.source_start_ms = word.start_ms;
        word.source_end_ms = word.end_ms;
        word.start_ms = shift_ms(word.source_start_ms, offset_ms);
        word.end_ms = shift_ms(word.source_end_ms, offset_ms);
    }
}

pub fn merge_track_words(mut tracks: Vec<Vec<Word>>) -> Vec<Word> {
    let mut words: Vec<Word> = tracks.drain(..).flatten().collect();
    words.sort_by_key(|word| (word.start_ms, word.end_ms));
    words
}

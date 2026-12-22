use crate::audio::wav::{i16_to_f32, ms_to_samples};
use crate::models::{CROSSFADE_MS, PROJECT_SAMPLE_RATE_HZ, PauseCandidate, TimedWord, Word};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRange {
    pub start_ms: u32,
    pub end_ms: u32,
}

pub fn kept_ranges(words: &[Word], pauses: &[PauseCandidate], duration_ms: u32) -> Vec<TimeRange> {
    let mut cut_ranges = words
        .iter()
        .filter(|word| word.is_cut)
        .map(|word| TimeRange {
            start_ms: word.start_ms,
            end_ms: word.end_ms.max(word.start_ms.saturating_add(1)),
        })
        .collect::<Vec<_>>();

    for pause in pauses {
        cut_ranges.push(TimeRange {
            start_ms: pause.start_ms,
            end_ms: pause.end_ms,
        });
    }

    invert_ranges(&merge_ranges(cut_ranges), duration_ms)
}

pub fn original_to_edited_ms(original_ms: u32, kept: &[TimeRange]) -> u32 {
    let mut edited = 0;
    for range in kept {
        if original_ms < range.start_ms {
            return edited;
        }
        if original_ms <= range.end_ms {
            return edited + (original_ms - range.start_ms);
        }
        edited += range.end_ms.saturating_sub(range.start_ms);
    }
    edited
}

pub fn timed_words(words: &[Word], kept: &[TimeRange]) -> Vec<TimedWord> {
    words
        .iter()
        .filter(|word| !word.is_cut)
        .map(|word| TimedWord {
            id: word.id.clone(),
            edited_start_ms: original_to_edited_ms(word.start_ms, kept),
            edited_end_ms: original_to_edited_ms(word.end_ms, kept),
        })
        .collect()
}

pub fn render_kept_audio(source: &[i16], kept: &[TimeRange], sample_rate_hz: u32) -> Vec<i16> {
    let fade_samples = ms_to_samples(CROSSFADE_MS, sample_rate_hz).max(1);
    let mut output: Vec<f32> = Vec::new();

    for range in kept {
        let start = ms_to_samples(range.start_ms, sample_rate_hz).min(source.len());
        let end = ms_to_samples(range.end_ms, sample_rate_hz).min(source.len());
        if end <= start {
            continue;
        }
        let mut slice: Vec<f32> = source[start..end].iter().copied().map(i16_to_f32).collect();
        let is_join = !output.is_empty();
        let has_following_cut = range.end_ms < kept.last().map(|last| last.end_ms).unwrap_or(0);
        fade_cut_edges(&mut slice, fade_samples, is_join, has_following_cut);
        output.extend_from_slice(&slice);
    }

    output
        .into_iter()
        .map(crate::audio::wav::f32_to_i16)
        .collect()
}

pub fn mix_tracks(tracks: &[Vec<i16>], offsets_ms: &[i32], sample_rate_hz: u32) -> Vec<i16> {
    let placements: Vec<(usize, usize)> = tracks
        .iter()
        .zip(offsets_ms.iter())
        .map(|(samples, offset_ms)| track_placement(samples.len(), *offset_ms, sample_rate_hz))
        .collect();

    let mut max_len = 0usize;
    for ((samples, _), (start, skip)) in tracks.iter().zip(offsets_ms.iter()).zip(placements.iter()) {
        max_len = max_len.max(start + samples.len().saturating_sub(*skip));
    }

    let mut mixed = vec![0.0f32; max_len];
    for ((samples, _), (start, skip)) in tracks.iter().zip(offsets_ms.iter()).zip(placements.iter()) {
        for (index, sample) in samples.iter().skip(*skip).enumerate() {
            mixed[start + index] += i16_to_f32(*sample);
        }
    }

    let peak = mixed.iter().fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    let scale = if peak > 1.0 { 1.0 / peak } else { 1.0 };
    mixed
        .into_iter()
        .map(|sample| crate::audio::wav::f32_to_i16(sample * scale))
        .collect()
}

fn track_placement(sample_count: usize, offset_ms: i32, sample_rate_hz: u32) -> (usize, usize) {
    if offset_ms >= 0 {
        (ms_to_samples(offset_ms as u32, sample_rate_hz), 0)
    } else {
        let skip = ms_to_samples(offset_ms.unsigned_abs(), sample_rate_hz).min(sample_count);
        (0, skip)
    }
}

fn fade_cut_edges(slice: &mut [f32], fade_samples: usize, fade_in: bool, fade_out: bool) {
    if slice.is_empty() {
        return;
    }
    let fade = fade_samples.min(slice.len() / 2).max(1);
    if fade_in {
        for index in 0..fade.min(slice.len()) {
            slice[index] *= index as f32 / fade as f32;
        }
    }
    if fade_out {
        let start = slice.len().saturating_sub(fade);
        for index in start..slice.len() {
            let remaining = slice.len() - index;
            slice[index] *= remaining as f32 / fade as f32;
        }
    }
}

fn merge_ranges(mut ranges: Vec<TimeRange>) -> Vec<TimeRange> {
    ranges.retain(|range| range.end_ms > range.start_ms);
    ranges.sort_by_key(|range| range.start_ms);
    let mut merged: Vec<TimeRange> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start_ms <= last.end_ms
        {
            last.end_ms = last.end_ms.max(range.end_ms);
            continue;
        }
        merged.push(range);
    }
    merged
}

fn invert_ranges(cuts: &[TimeRange], duration_ms: u32) -> Vec<TimeRange> {
    let mut kept = Vec::new();
    let mut cursor = 0;
    for cut in cuts {
        if cut.start_ms > cursor {
            kept.push(TimeRange {
                start_ms: cursor,
                end_ms: cut.start_ms.min(duration_ms),
            });
        }
        cursor = cursor.max(cut.end_ms);
    }
    if cursor < duration_ms {
        kept.push(TimeRange {
            start_ms: cursor,
            end_ms: duration_ms,
        });
    }
    kept
}

pub fn project_duration_ms(track_durations: &[(u32, i32)]) -> u32 {
    track_durations
        .iter()
        .map(|(duration_ms, offset_ms)| {
            if *offset_ms >= 0 {
                duration_ms.saturating_add(*offset_ms as u32)
            } else {
                duration_ms.saturating_sub(offset_ms.unsigned_abs())
            }
        })
        .max()
        .unwrap_or(0)
}

#[allow(dead_code)]
pub fn default_sample_rate() -> u32 {
    PROJECT_SAMPLE_RATE_HZ
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Word;

    fn word(id: &str, start_ms: u32, end_ms: u32, is_cut: bool) -> Word {
        Word {
            id: id.to_string(),
            text: id.to_string(),
            original_text: id.to_string(),
            start_ms,
            end_ms,
            source_start_ms: start_ms,
            source_end_ms: end_ms,
            speaker_id: "s1".to_string(),
            is_cut,
            is_filler: false,
        }
    }

    #[test]
    fn cutting_a_word_removes_its_time_range() {
        let words = vec![word("a", 0, 100, false), word("b", 100, 200, true)];
        let kept = kept_ranges(&words, &[], 200);
        assert_eq!(
            kept,
            vec![TimeRange {
                start_ms: 0,
                end_ms: 100
            }]
        );
    }

    #[test]
    fn restoring_is_the_inverse_of_cutting() {
        let words = vec![word("a", 0, 100, false), word("b", 100, 200, false)];
        let kept = kept_ranges(&words, &[], 200);
        assert_eq!(kept[0].end_ms, 200);
    }

    #[test]
    fn edited_time_skips_cut_regions() {
        let kept = vec![
            TimeRange {
                start_ms: 0,
                end_ms: 100,
            },
            TimeRange {
                start_ms: 200,
                end_ms: 300,
            },
        ];
        assert_eq!(original_to_edited_ms(250, &kept), 150);
    }

    #[test]
    fn negative_track_offset_trims_the_start_instead_of_ignoring_the_shift() {
        let samples = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let mixed = mix_tracks(&[samples], &[-1], 1000);
        assert_eq!(mixed.len(), 7);
        assert_eq!(mixed[0], 2);
        assert_eq!(project_duration_ms(&[(8, -1)]), 7);
    }

    #[test]
    fn cutting_a_word_keeps_the_edited_audio_length_aligned_with_captions() {
        let source = vec![1000i16; 48_000];
        let kept = vec![
            TimeRange {
                start_ms: 0,
                end_ms: 200,
            },
            TimeRange {
                start_ms: 400,
                end_ms: 1000,
            },
        ];
        let edited = render_kept_audio(&source, &kept, 48_000);
        let expected = ms_to_samples(200, 48_000) + ms_to_samples(600, 48_000);
        assert_eq!(edited.len(), expected);
    }
}

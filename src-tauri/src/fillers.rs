use crate::models::{LONG_PAUSE_MS, PauseCandidate, Word};

const FILLER_WORDS: [&str; 12] = [
    "um", "uh", "uhh", "umm", "er", "ah", "hmm", "mm", "mhm", "erm", "uhhuh", "huh",
];

pub fn mark_fillers(words: &mut [Word]) {
    for word in words.iter_mut() {
        word.is_filler = is_filler_token(&word.text);
    }
}

pub fn is_filler_token(text: &str) -> bool {
    let normalized = normalize_token(text);
    FILLER_WORDS.contains(&normalized.as_str())
}

pub fn pause_candidates(words: &[Word]) -> Vec<PauseCandidate> {
    let kept: Vec<&Word> = words.iter().filter(|word| !word.is_cut).collect();
    let mut pauses = Vec::new();
    for pair in kept.windows(2) {
        let previous = pair[0];
        let next = pair[1];
        let gap = next.start_ms.saturating_sub(previous.end_ms);
        if gap >= LONG_PAUSE_MS {
            pauses.push(PauseCandidate {
                id: format!("pause-{}-{}", previous.id, next.id),
                start_ms: previous.end_ms,
                end_ms: next.start_ms,
                duration_ms: gap,
            });
        }
    }
    pauses
}

pub fn resolve_accepted_pauses(words: &[Word], accepted: &[PauseCandidate]) -> Vec<PauseCandidate> {
    let current = pause_candidates(words);
    accepted
        .iter()
        .filter_map(|pause| {
            current
                .iter()
                .find(|candidate| candidate.id == pause.id)
                .cloned()
                .or_else(|| {
                    if pause.end_ms > pause.start_ms {
                        Some(pause.clone())
                    } else {
                        None
                    }
                })
        })
        .collect()
}

pub fn normalize_token(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(|character| character.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Word;

    fn word(id: &str, text: &str, start_ms: u32, end_ms: u32) -> Word {
        Word {
            id: id.to_string(),
            text: text.to_string(),
            original_text: text.to_string(),
            start_ms,
            end_ms,
            source_start_ms: start_ms,
            source_end_ms: end_ms,
            speaker_id: "s1".to_string(),
            is_cut: false,
            is_filler: false,
        }
    }

    #[test]
    fn detects_um_with_punctuation() {
        assert!(is_filler_token("Um,"));
        assert!(!is_filler_token("umbrella"));
    }

    #[test]
    fn lists_long_pauses_without_cutting_them() {
        let words = vec![word("1", "Hello", 0, 200), word("2", "there", 1200, 1500)];
        let pauses = pause_candidates(&words);
        assert_eq!(pauses.len(), 1);
        assert_eq!(pauses[0].duration_ms, 1000);
        assert!(!words[0].is_cut);
    }

    #[test]
    fn finds_the_pause_after_a_cut_filler() {
        let mut words = vec![
            word("1", "Hello", 0, 200),
            word("2", "um", 200, 280),
            word("3", "there", 1200, 1500),
        ];
        words[1].is_cut = true;
        let pauses = pause_candidates(&words);
        assert_eq!(pauses.len(), 1);
        assert_eq!(pauses[0].start_ms, 200);
        assert_eq!(pauses[0].end_ms, 1200);
    }
}

use crate::fillers::normalize_token;
use crate::models::{GlossarySuggestion, Word};

pub fn suggestions(words: &[Word], glossary: &[String]) -> Vec<GlossarySuggestion> {
    let mut found = Vec::new();
    for word in words {
        if word.is_cut {
            continue;
        }
        if let Some(term) = closest_term(&word.text, glossary)
            && normalize_token(&word.text) != normalize_token(&term)
        {
            found.push(GlossarySuggestion {
                word_id: word.id.clone(),
                current_text: word.text.clone(),
                suggested_text: preserve_punctuation(&word.text, &term),
            });
        }
    }
    found
}

fn closest_term(text: &str, glossary: &[String]) -> Option<String> {
    let token = normalize_token(text);
    if token.len() < 3 {
        return None;
    }
    glossary.iter().find_map(|term| {
        let candidate = normalize_token(term);
        let distance = levenshtein(&token, &candidate);
        let allowed = if candidate.len() <= 5 { 1 } else { 2 };
        if distance > 0 && distance <= allowed {
            Some(term.clone())
        } else {
            None
        }
    })
}

fn preserve_punctuation(original: &str, replacement: &str) -> String {
    let trailing: String = original
        .chars()
        .rev()
        .take_while(|character| !character.is_alphanumeric())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("{replacement}{trailing}")
}

fn levenshtein(left: &str, right: &str) -> usize {
    let left_chars: Vec<char> = left.chars().collect();
    let right_chars: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right_chars.len()).collect();
    let mut current = vec![0; right_chars.len() + 1];

    for (left_index, left_char) in left_chars.iter().enumerate() {
        current[0] = left_index + 1;
        for (right_index, right_char) in right_chars.iter().enumerate() {
            let substitution = if left_char == right_char { 0 } else { 1 };
            current[right_index + 1] = (previous[right_index + 1] + 1)
                .min(current[right_index] + 1)
                .min(previous[right_index] + substitution);
        }
        previous.clone_from(&current);
    }
    previous[right_chars.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Word;

    #[test]
    fn suggests_a_listed_name_for_a_near_miss() {
        let words = vec![Word {
            id: "w1".to_string(),
            text: "Cuttrance,".to_string(),
            original_text: "Cuttrance,".to_string(),
            start_ms: 0,
            end_ms: 200,
            source_start_ms: 0,
            source_end_ms: 200,
            speaker_id: "s1".to_string(),
            is_cut: false,
            is_filler: false,
        }];
        let found = suggestions(&words, &["Cutterance".to_string()]);
        assert_eq!(found[0].suggested_text, "Cutterance,");
    }
}

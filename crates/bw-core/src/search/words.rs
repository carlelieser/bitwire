use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::scripts::{is_accent, is_unspaced, letter_fold};

pub fn search_words(text: &str) -> Vec<String> {
    let folded = folded(text);
    let mut words = Vec::new();
    let runs = folded.split(|character: char| !is_word_part(character));
    for run in runs.filter(|run| !run.is_empty()) {
        push_run(run, &mut words);
    }
    distinct(words)
}

/// Folded as search words are, so neither case nor accents move it.
pub fn sort_name(name: &str) -> String {
    folded(name)
}

fn folded(text: &str) -> String {
    let mut lowered = String::with_capacity(text.len());
    for character in text.nfkd().flat_map(char::to_lowercase) {
        match letter_fold(character) {
            Some(folded) => lowered.push_str(folded),
            None if is_dropped_mark(character) => {}
            None => lowered.push(character),
        }
    }
    lowered.nfc().collect()
}

fn is_dropped_mark(character: char) -> bool {
    is_combining_mark(character) && is_accent(character)
}

fn is_word_part(character: char) -> bool {
    character.is_alphanumeric() || is_combining_mark(character)
}

fn letters(run: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = run
        .char_indices()
        .filter(|(at, character)| *at == 0 || !is_combining_mark(*character))
        .map(|(at, _)| at)
        .collect();
    starts.push(run.len());
    starts.windows(2).map(|pair| &run[pair[0]..pair[1]]).collect()
}

fn is_unspaced_letter(letter: &str) -> bool {
    letter.chars().next().is_some_and(is_unspaced)
}

fn push_run(run: &str, words: &mut Vec<String>) {
    let letters = letters(run);
    let stretches = letters.chunk_by(|left, right| is_unspaced_letter(left) == is_unspaced_letter(right));
    for stretch in stretches {
        if is_unspaced_letter(stretch[0]) {
            push_grams(stretch, words);
        } else {
            words.push(stretch.concat());
        }
    }
}

/// So a query finds any stretch of the text, a single letter included.
fn push_grams(letters: &[&str], words: &mut Vec<String>) {
    for pair in letters.windows(2) {
        words.push(pair.concat());
    }
    if let Some(last) = letters.last() {
        words.push((*last).to_owned());
    }
}

fn distinct(mut words: Vec<String>) -> Vec<String> {
    words.sort_unstable();
    words.dedup();
    let mut kept: Vec<String> = Vec::with_capacity(words.len());
    for word in words.into_iter().rev() {
        let is_covered = kept
            .last()
            .is_some_and(|longer| longer.starts_with(word.as_str()));
        if !is_covered {
            kept.push(word);
        }
    }
    kept.reverse();
    kept
}

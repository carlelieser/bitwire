//! Text to search words (FEATURES F-3.4): the one rule both the indexed
//! side and the query side of every store go through.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::scripts::{is_accent, is_unspaced, letter_fold};

/// The search words of `text`, each once, leaving out any word that starts
/// another: `text` in compatibility form, lower case, without accents, cut
/// at whatever is not a letter, digit, or mark, and each run of a script
/// written without spaces cut again into overlapping two-letter grams.
pub fn search_words(text: &str) -> Vec<String> {
    let folded = folded(text);
    let mut words = Vec::new();
    let runs = folded.split(|character: char| !is_word_part(character));
    for run in runs.filter(|run| !run.is_empty()) {
        push_run(run, &mut words);
    }
    distinct(words)
}

/// A job's name as it sorts (FEATURES §5 "Sorting and order"): folded as
/// its search words are, so neither case nor accents move it, and
/// compared by code point.
pub fn sort_name(name: &str) -> String {
    folded(name)
}

/// `text` in NFKD, each character in lower case and folded, accents
/// dropped, then composed again.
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

/// A run's letters, each with the marks after it.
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

/// Splits `run` where it moves into or out of an unspaced script; spaced
/// stretches are words, unspaced ones become grams.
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

/// Every two neighbouring letters, and the last letter alone, so a query
/// finds any stretch of the text, a single letter included.
fn push_grams(letters: &[&str], words: &mut Vec<String>) {
    for pair in letters.windows(2) {
        words.push(pair.concat());
    }
    if let Some(last) = letters.last() {
        words.push((*last).to_owned());
    }
}

/// Each word once, without the words that start another: every word that
/// starts the longer one also starts the shorter.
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

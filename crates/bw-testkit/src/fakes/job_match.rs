//! [`JobMatch`] in memory, as the SQLite store's FTS5 `unicode61`
//! tokenizer with `remove_diacritics 2` reads text.

use bw_core::job::JobState;
use bw_core::ports::{JobMatch, JobRecord, search_words};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub fn matches(job: &JobRecord, filter: &JobMatch) -> bool {
    let is_in_state = filter.states.is_empty() || filter.states.contains(&JobState::from(job.state));
    let is_in_queue = filter.queue.is_none_or(|queue| job.queue == queue);
    let is_listed = is_in_state && is_in_queue;
    let is_in_ranges = filter.added.contains(job.created_at) && filter.size.contains(job.total_bytes);
    let is_found = filter.text.as_deref().is_none_or(|text| has_words(job, text));
    is_listed && is_in_ranges && is_found
}

/// Every word of `text` starts a word of the job's name or URL.
fn has_words(job: &JobRecord, text: &str) -> bool {
    let wanted: Vec<String> = search_words(text).map(folded).collect();
    let indexed = format!("{} {}", job.name, job.input);
    let words: Vec<String> = search_words(&indexed).map(folded).collect();
    let is_word_start = |word: &String| words.iter().any(|candidate| candidate.starts_with(word.as_str()));
    !wanted.is_empty() && wanted.iter().all(is_word_start)
}

/// Lower case, with an ASCII letter's accents dropped.
fn folded(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(unaccented)
        .collect()
}

fn unaccented(character: char) -> char {
    let mut parts = std::iter::once(character).nfd();
    let base = parts.next().unwrap_or(character);
    let is_accented_ascii = base.is_ascii_alphabetic() && parts.all(is_combining_mark);
    if is_accented_ascii { base } else { character }
}

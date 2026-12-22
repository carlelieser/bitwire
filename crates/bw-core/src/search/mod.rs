//! History search (FEATURES F-3.4): the words a job is found by and the
//! words of a query, by one rule, so every store finds the same jobs.

mod indexed;
mod scripts;
mod words;

pub use indexed::job_words;
pub use words::search_words;

/// Whether each of `wanted` starts one of `words`; never for no words.
pub fn starts_words(wanted: &[String], words: &[String]) -> bool {
    let starts_a_word = |word: &String| words.iter().any(|candidate| candidate.starts_with(word.as_str()));
    !wanted.is_empty() && wanted.iter().all(starts_a_word)
}

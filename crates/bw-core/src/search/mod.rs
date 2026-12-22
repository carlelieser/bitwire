//! History search (FEATURES F-3.4): the words a job is found by and the
//! words of a query, by one rule, so every store finds the same jobs.

mod indexed;
mod query;
mod scripts;
mod words;

pub use indexed::job_words;
pub use query::{MAX_QUERY_BYTES, MAX_QUERY_WORDS, QueryLimit, SearchText};
pub use words::{search_words, sort_name};

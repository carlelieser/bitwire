//! A query's search words, within the limits that bound what one search
//! costs the store (FEATURES F-3.4).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::search_words;

/// The longest query, in bytes of UTF-8.
pub const MAX_QUERY_BYTES: usize = 1_024;
/// The most search words a query may have once repeats are dropped.
pub const MAX_QUERY_WORDS: usize = 16;

/// The limit a refused query went past (`data.queryLimit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum QueryLimit {
    /// More than `maxBytes` bytes of text.
    TooLong {
        #[serde(rename = "maxBytes")]
        max_bytes: u64,
    },
    /// More than `max` search words.
    TooManyWords { max: u64 },
}

/// The search words of a query that is within both limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchText {
    words: Vec<String>,
}

impl SearchText {
    pub fn parse(text: &str) -> Result<Self, QueryLimit> {
        if text.len() > MAX_QUERY_BYTES {
            return Err(QueryLimit::TooLong {
                max_bytes: MAX_QUERY_BYTES as u64,
            });
        }
        let words = search_words(text);
        if words.len() > MAX_QUERY_WORDS {
            return Err(QueryLimit::TooManyWords {
                max: MAX_QUERY_WORDS as u64,
            });
        }
        Ok(Self { words })
    }

    /// Each word once; none when the text had no words.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Whether each word starts one of `words`; never for a query without
    /// words.
    pub fn is_found_in(&self, words: &[String]) -> bool {
        let starts_a_word =
            |word: &String| words.iter().any(|candidate| candidate.starts_with(word.as_str()));
        !self.words.is_empty() && self.words.iter().all(starts_a_word)
    }
}

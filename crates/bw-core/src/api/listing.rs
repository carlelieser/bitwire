//! How much of what a call added, changed, or left out its result lists
//! (ARCHITECTURE §9.2): the first entries, at most [`MAX_LISTED`] of them
//! and [`MAX_LISTED_BYTES`] of them as JSON, while counts say how many
//! there were in all. One rule for every result that lists, so no result
//! outgrows a message however many jobs a call touched.

use std::io;

use serde::Serialize;
use serde_json::Value;

/// The most entries one list of a result holds.
pub const MAX_LISTED: usize = 1_000;
/// The most bytes one list of a result holds as JSON.
pub const MAX_LISTED_BYTES: usize = 4 * 1024 * 1024;
/// The most ids one result lists beside its views: about 29 bytes each as
/// JSON, so under 3 MiB, and every id of an add, which takes at most
/// `MAX_ADD_ROWS` inputs.
pub const MAX_LISTED_IDS: usize = 100_000;

/// The first `max_entries` entries, at most `max_bytes` of them as a JSON
/// array, and the ids of the first `max_ids`; [`Listing::default`] is the
/// engine's rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    pub max_entries: usize,
    pub max_bytes: usize,
    pub max_ids: usize,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            max_entries: MAX_LISTED,
            max_bytes: MAX_LISTED_BYTES,
            max_ids: MAX_LISTED_IDS,
        }
    }
}

impl Listing {
    /// The entries this rule lists of `entries`, in order, as the JSON the
    /// result carries: each is encoded once, and the list stops before the
    /// first that would pass either bound.
    pub fn first<T: Serialize>(self, entries: impl IntoIterator<Item = T>) -> serde_json::Result<Vec<Value>> {
        let mut bytes = EMPTY_ARRAY;
        let mut listed = Vec::new();
        for entry in entries.into_iter().take(self.max_entries) {
            let value = serde_json::to_value(entry)?;
            let separator = usize::from(!listed.is_empty());
            bytes = bytes.saturating_add(separator + encoded_len(&value));
            if bytes > self.max_bytes {
                break;
            }
            listed.push(value);
        }
        Ok(listed)
    }

    /// The ids this rule lists of `ids`: the first `max_ids`, in order.
    pub fn first_ids(self, ids: impl IntoIterator<Item = String>) -> Vec<String> {
        ids.into_iter().take(self.max_ids).collect()
    }
}

/// `[]`.
const EMPTY_ARRAY: usize = 2;

/// How many bytes `value` takes as JSON, counted without writing them.
pub fn encoded_len(value: &impl Serialize) -> usize {
    let mut counter = Counter(0);
    match serde_json::to_writer(&mut counter, value) {
        Ok(()) => counter.0,
        Err(_) => usize::MAX,
    }
}

/// A writer that keeps only how much was written.
struct Counter(usize);

impl io::Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

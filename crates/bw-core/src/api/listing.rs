//! One bound for every listing result, so none outgrows a message.

use std::io;

use serde::Serialize;
use serde_json::Value;

pub const MAX_LISTED: usize = 1_000;
pub const MAX_LISTED_BYTES: usize = 4 * 1024 * 1024;
/// About 29 JSON bytes each, so under 3 MiB.
pub const MAX_LISTED_IDS: usize = 100_000;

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

    pub fn first_ids(self, ids: impl IntoIterator<Item = String>) -> Vec<String> {
        ids.into_iter().take(self.max_ids).collect()
    }
}

/// `[]`.
const EMPTY_ARRAY: usize = 2;

pub fn encoded_len(value: &impl Serialize) -> usize {
    let mut counter = Counter(0);
    match serde_json::to_writer(&mut counter, value) {
        Ok(()) => counter.0,
        Err(_) => usize::MAX,
    }
}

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

//! A range waiting for a connection.

use std::ops::Range;

/// A range waiting for a connection, and how often it was already retried.
#[derive(Debug)]
pub(super) struct Pending {
    pub range: Range<u64>,
    pub retries: u32,
    /// A connection gave it back to wait out a quiet period.
    pub is_given_back: bool,
}

impl Pending {
    pub fn fresh(range: Range<u64>) -> Self {
        Self::retried(range, 0)
    }

    pub fn retried(range: Range<u64>, retries: u32) -> Self {
        Self {
            range,
            retries,
            is_given_back: false,
        }
    }
}

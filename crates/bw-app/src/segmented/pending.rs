//! A range waiting for a connection.

use std::ops::Range;

use super::link::Link;

/// A range waiting for a connection, and how often it was already retried.
#[derive(Debug)]
pub(super) struct Pending {
    pub range: Range<u64>,
    pub retries: u32,
    /// A connection gave it back to wait out a quiet period.
    pub is_given_back: bool,
    /// It failed a content digest: see [`Link::is_recheck`].
    pub is_recheck: bool,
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
            is_recheck: false,
        }
    }

    /// `range`, taken back from `link`, with its tries and whether it is
    /// fetched again after failing a content digest.
    pub fn of(link: &Link, range: Range<u64>) -> Self {
        Self {
            is_recheck: link.is_recheck,
            ..Self::retried(range, link.retries)
        }
    }
}

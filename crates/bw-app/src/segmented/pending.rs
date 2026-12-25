use std::ops::Range;

use super::link::Link;

#[derive(Debug)]
pub(super) struct Pending {
    pub range: Range<u64>,
    pub retries: u32,
    pub is_given_back: bool,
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

    pub fn of(link: &Link, range: Range<u64>) -> Self {
        Self {
            is_recheck: link.is_recheck,
            ..Self::retried(range, link.retries)
        }
    }
}

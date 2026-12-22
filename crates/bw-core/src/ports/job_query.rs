//! Which jobs [`StatePort::find_jobs`](super::StatePort::find_jobs) reads:
//! history search and the job list's filters (FEATURES F-3.4).

use crate::ids::{JobId, QueueId};
use crate::job::JobState;
use crate::time::Timestamp;

/// A page of the jobs that match `filter`, by id, so oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobQuery {
    pub filter: JobMatch,
    /// Only jobs whose id comes after this one.
    pub after: Option<JobId>,
    /// At most this many jobs.
    pub limit: usize,
}

/// Jobs that match every field given; the default matches every job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobMatch {
    /// Each of its [`search_words`] starts a word of the job's name or
    /// URL, the host's words included, ignoring case and the accents of
    /// Latin letters. Text without words matches no job.
    pub text: Option<String>,
    /// Jobs in any of these states; empty for any state.
    pub states: Vec<JobState>,
    pub queue: Option<QueueId>,
    pub added: TimeRange,
    /// Bounds on the total size; a job of unknown size is outside any bound.
    pub size: SizeRange,
}

/// Added at or after `since`, and before `before`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeRange {
    pub since: Option<Timestamp>,
    pub before: Option<Timestamp>,
}

/// From `min` to `max` bytes, both included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeRange {
    pub min: Option<u64>,
    pub max: Option<u64>,
}

impl SizeRange {
    pub fn is_bounded(self) -> bool {
        self.min.is_some() || self.max.is_some()
    }

    /// Whether a job of `total` bytes is inside both bounds.
    pub fn contains(self, total: Option<u64>) -> bool {
        let Some(total) = total else {
            return !self.is_bounded();
        };
        self.min.is_none_or(|min| total >= min) && self.max.is_none_or(|max| total <= max)
    }
}

impl TimeRange {
    pub fn contains(self, at: Timestamp) -> bool {
        self.since.is_none_or(|since| at >= since) && self.before.is_none_or(|before| at < before)
    }
}

/// The words of search text: its runs of letters and digits.
pub fn search_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

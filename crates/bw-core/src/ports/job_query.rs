//! Which jobs [`StatePort::find_jobs`](super::StatePort::find_jobs) reads:
//! history search and the job list's filters (FEATURES F-3.4).

use std::cmp::Ordering;

use super::JobRecord;
use crate::ids::{JobId, QueueId};
use crate::job::JobState;
use crate::search::{SearchText, sort_name};
use crate::time::Timestamp;

/// A page of the jobs that match `filter`, in `order`. It has no default:
/// a page of none is never what a caller wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobQuery {
    pub filter: JobMatch,
    pub order: JobOrder,
    /// Only jobs after this one in `order`; its key is of `order.by`.
    pub after: Option<JobCursor>,
    /// At most this many jobs.
    pub limit: usize,
}

/// Jobs by `by`, then by id, both in `direction`; the default is by id,
/// so oldest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobOrder {
    pub by: SortBy,
    pub direction: Direction,
}

/// What jobs are sorted by (FEATURES §5 "Sorting and order").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Id,
    /// The time added.
    Added,
    /// The name as [`sort_name`] folds it.
    Name,
    /// The total size; an unknown size comes before every known one.
    Size,
    /// The state's wire name, so `active` comes first.
    State,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ascending,
    Descending,
}

/// Where a page starts: after job `id`, which sorted at `key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobCursor {
    pub id: JobId,
    pub key: SortKey,
}

/// What a job sorts at by one [`SortBy`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortKey {
    Id,
    Added(Timestamp),
    Name(String),
    Size(Option<u64>),
    State(JobState),
}

impl SortKey {
    pub fn of(by: SortBy, job: &JobRecord) -> Self {
        match by {
            SortBy::Id => Self::Id,
            SortBy::Added => Self::Added(job.created_at),
            SortBy::Name => Self::Name(sort_name(&job.name)),
            SortBy::Size => Self::Size(job.total_bytes),
            SortBy::State => Self::State(JobState::from(job.state)),
        }
    }

    pub fn by(&self) -> SortBy {
        match self {
            Self::Id => SortBy::Id,
            Self::Added(_) => SortBy::Added,
            Self::Name(_) => SortBy::Name,
            Self::Size(_) => SortBy::Size,
            Self::State(_) => SortBy::State,
        }
    }

    /// `None` for keys of two different [`SortBy`].
    fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Id, Self::Id) => Some(Ordering::Equal),
            (Self::Added(left), Self::Added(right)) => Some(left.cmp(right)),
            (Self::Name(left), Self::Name(right)) => Some(left.cmp(right)),
            (Self::Size(left), Self::Size(right)) => Some(left.cmp(right)),
            (Self::State(left), Self::State(right)) => Some(left.name().cmp(right.name())),
            _ => None,
        }
    }
}

impl JobQuery {
    /// Whether the cursor, if any, is of this query's order.
    pub fn has_cursor_of_order(&self) -> bool {
        self.after
            .as_ref()
            .is_none_or(|cursor| cursor.key.by() == self.order.by)
    }

    /// Whether `job` comes after the cursor; every job does without one.
    pub fn is_after_cursor(&self, job: &JobRecord) -> bool {
        let Some(cursor) = &self.after else {
            return true;
        };
        let key = SortKey::of(self.order.by, job);
        self.order.place(&key, job.id, cursor) == Some(Ordering::Greater)
    }
}

impl JobCursor {
    /// The cursor of a page that ends with `job`.
    pub fn after(job: &JobRecord, by: SortBy) -> Self {
        Self {
            id: job.id,
            key: SortKey::of(by, job),
        }
    }
}

impl JobOrder {
    /// Where the job at `key` and `id` goes against `cursor`, in this
    /// order; `None` when the cursor's key is of another [`SortBy`].
    pub fn place(self, key: &SortKey, id: JobId, cursor: &JobCursor) -> Option<Ordering> {
        let ascending = key.compare(&cursor.key)?.then(id.cmp(&cursor.id));
        Some(match self.direction {
            Direction::Ascending => ascending,
            Direction::Descending => ascending.reverse(),
        })
    }

    /// The order of two jobs.
    pub fn compare(self, left: &JobRecord, right: &JobRecord) -> Ordering {
        let cursor = JobCursor::after(right, self.by);
        self.place(&SortKey::of(self.by, left), left.id, &cursor)
            .expect("keys of one SortBy")
    }
}

/// Jobs that match every field given; the default matches every job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobMatch {
    /// Each of its words starts one of the job's
    /// [`job_words`](crate::search::job_words). Text without words matches
    /// no job.
    pub text: Option<SearchText>,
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

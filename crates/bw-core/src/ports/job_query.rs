//! Which jobs [`StatePort::find_jobs`](super::StatePort::find_jobs) reads:
//! history search and the job list's filters (FEATURES F-3.4).

use std::cmp::Ordering;

use super::JobRecord;
use crate::checksum::{Checksum, ChecksumScope};
use crate::id_prefix::IdPrefix;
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

/// A page of a [`JobQuery`]: its jobs in order, and where the page after
/// it starts, at the key the store sorted the last job at, so a page
/// follows on whatever the store's keys hold; `None` for an empty page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundJobs {
    pub jobs: Vec<JobRecord>,
    pub next: Option<JobCursor>,
}

/// A page of a [`JobQuery`] as a list shows it: at most `limit` items in
/// order; where the page after it starts, at the key the store sorted its
/// last item at, only when more jobs follow; and, when
/// [`JobQuery::has_total`], how many jobs its filter matches in all, read
/// together so they agree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPage<T> {
    pub items: Vec<T>,
    pub next: Option<JobCursor>,
    pub total: Option<u64>,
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
    /// The state's [rank](JobState::rank) in a job's life.
    State,
    /// What the job's checksums found: a mismatch, then unverified, then
    /// verified, then none ([`checksum_rank`]).
    Checksum,
    /// The job's place in the queues' order, lowest first: a queue starts
    /// its jobs in it (F-3.1).
    Position,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ascending,
    Descending,
}

/// Where a page starts: after job `id`, which sorted at `key` in
/// `direction`; a cursor serves only the order it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobCursor {
    pub id: JobId,
    pub key: SortKey,
    pub direction: Direction,
}

/// What a job sorts at by one [`SortBy`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortKey {
    Id,
    Added(Timestamp),
    Name(String),
    Size(Option<u64>),
    State(JobState),
    /// A [`checksum_rank`].
    Checksum(u8),
    Position(i64),
}

impl SortKey {
    pub fn of(by: SortBy, job: &JobRecord) -> Self {
        match by {
            SortBy::Id => Self::Id,
            SortBy::Added => Self::Added(job.created_at),
            SortBy::Name => Self::Name(sort_name(&job.name)),
            SortBy::Size => Self::Size(job.total_bytes),
            SortBy::State => Self::State(JobState::from(job.state)),
            SortBy::Checksum => Self::Checksum(checksum_rank(job)),
            SortBy::Position => Self::Position(job.position),
        }
    }

    pub fn by(&self) -> SortBy {
        match self {
            Self::Id => SortBy::Id,
            Self::Added(_) => SortBy::Added,
            Self::Name(_) => SortBy::Name,
            Self::Size(_) => SortBy::Size,
            Self::State(_) => SortBy::State,
            Self::Checksum(_) => SortBy::Checksum,
            Self::Position(_) => SortBy::Position,
        }
    }

    /// `None` for keys of two different [`SortBy`].
    fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Id, Self::Id) => Some(Ordering::Equal),
            (Self::Added(left), Self::Added(right)) => Some(left.cmp(right)),
            (Self::Name(left), Self::Name(right)) => Some(left.cmp(right)),
            (Self::Size(left), Self::Size(right)) => Some(left.cmp(right)),
            (Self::State(left), Self::State(right)) => Some(left.rank().cmp(&right.rank())),
            (Self::Checksum(left), Self::Checksum(right)) => Some(left.cmp(right)),
            (Self::Position(left), Self::Position(right)) => Some(left.cmp(right)),
            _ => None,
        }
    }
}

impl JobQuery {
    /// Whether its page carries the total: only the first page, asked for
    /// without a cursor, of a list without ids, as a list of ids re-checks
    /// jobs a client already holds and counts nothing it needs.
    pub fn has_total(&self) -> bool {
        self.after.is_none() && self.filter.ids.is_empty()
    }

    /// Whether the cursor, if any, is of this query's order: its sort and
    /// its direction.
    pub fn has_cursor_of_order(&self) -> bool {
        self.after
            .as_ref()
            .is_none_or(|cursor| cursor.order() == self.order)
    }

    /// Whether `job` comes after the cursor; every job does without one.
    pub fn is_after_cursor(&self, job: &JobRecord) -> bool {
        let Some(cursor) = &self.after else {
            return true;
        };
        let at = JobCursor::after(job, self.order);
        self.order.place(&at, cursor) == Some(Ordering::Greater)
    }
}

impl JobCursor {
    /// The cursor of a page in `order` that ends with `job`.
    pub fn after(job: &JobRecord, order: JobOrder) -> Self {
        Self {
            id: job.id,
            key: SortKey::of(order.by, job),
            direction: order.direction,
        }
    }

    /// The order this cursor serves.
    pub fn order(&self) -> JobOrder {
        JobOrder {
            by: self.key.by(),
            direction: self.direction,
        }
    }
}

/// What a job's checksums found, as the job list sorts them: 0 when one
/// differs from the file, 1 while one is not verified, 2 when all are, and
/// 3 without one. A piece checksum of a job that stopped checking
/// `Content-Digest` is left out, as the job list leaves it out. It cannot
/// know which algorithms a verifier computes, so one no verifier computes
/// counts as unverified.
pub fn checksum_rank(job: &JobRecord) -> u8 {
    let is_enforced = |checksum: &&Checksum| {
        let is_piece = matches!(checksum.scope, ChecksumScope::Range(_));
        !(is_piece && job.ignores_content_digest)
    };
    let enforced: Vec<&Checksum> = job.checksums.iter().filter(is_enforced).collect();
    if enforced.is_empty() {
        3
    } else if enforced.iter().any(|checksum| checksum.is_mismatch()) {
        0
    } else if enforced.iter().all(|checksum| checksum.is_verified()) {
        2
    } else {
        1
    }
}

impl JobOrder {
    /// Where the job at `at` goes against `cursor`, in this order; `None`
    /// when the cursor's key is of another [`SortBy`].
    pub fn place(self, at: &JobCursor, cursor: &JobCursor) -> Option<Ordering> {
        let ascending = at.key.compare(&cursor.key)?.then(at.id.cmp(&cursor.id));
        Some(match self.direction {
            Direction::Ascending => ascending,
            Direction::Descending => ascending.reverse(),
        })
    }

    /// The order of two jobs.
    pub fn compare(self, left: &JobRecord, right: &JobRecord) -> Ordering {
        let cursor = JobCursor::after(right, self);
        self.place(&JobCursor::after(left, self), &cursor)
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
    /// Jobs in this category, by id (FEATURES F-3.3).
    pub category: Option<String>,
    /// Only these jobs; empty for any job. An id of no job matches none.
    pub ids: Vec<JobId>,
    /// Only jobs whose id starts with this, read as a range of the primary
    /// key.
    pub id_prefix: Option<IdPrefix>,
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

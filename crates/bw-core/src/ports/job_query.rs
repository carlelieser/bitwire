use std::cmp::Ordering;

use super::JobRecord;
use crate::checksum::{Checksum, ChecksumScope};
use crate::id_prefix::IdPrefix;
use crate::ids::{JobId, QueueId};
use crate::job::JobState;
use crate::search::{SearchText, sort_name};
use crate::time::Timestamp;

/// No default: a page of none is never what a caller wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobQuery {
    pub filter: JobMatch,
    pub order: JobOrder,
    pub after: Option<JobCursor>,
    pub limit: usize,
}

/// The next page starts at the store's own key for the last job, so paging
/// follows whatever the store sorted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundJobs {
    pub jobs: Vec<JobRecord>,
    pub next: Option<JobCursor>,
}

/// Items, cursor, and total are read together so they agree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPage<T> {
    pub items: Vec<T>,
    pub next: Option<JobCursor>,
    pub total: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobOrder {
    pub by: SortBy,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Id,
    /// The time added.
    Added,
    Name,
    /// The total size; an unknown size comes before every known one.
    Size,
    State,
    Checksum,
    Position,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ascending,
    Descending,
}

/// A cursor serves only the order it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobCursor {
    pub id: JobId,
    pub key: SortKey,
    pub direction: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortKey {
    Id,
    Added(Timestamp),
    Name(String),
    Size(Option<u64>),
    State(JobState),
    Checksum(u8),
    Position(i64),
}

impl SortKey {
    pub fn of(by: SortBy, job: &JobRecord) -> Self {
        match by {
            SortBy::Id => Self::Id,
            SortBy::Added => Self::Added(job.status.created_at),
            SortBy::Name => Self::Name(sort_name(&job.source.name)),
            SortBy::Size => Self::Size(job.content.total_bytes),
            SortBy::State => Self::State(JobState::from(job.status.state)),
            SortBy::Checksum => Self::Checksum(checksum_rank(job)),
            SortBy::Position => Self::Position(job.scheduling.position),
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
    /// Only a first page without ids: a list of ids re-checks jobs a client
    /// already holds.
    pub fn has_total(&self) -> bool {
        self.after.is_none() && self.filter.ids.is_empty()
    }

    pub fn has_cursor_of_order(&self) -> bool {
        self.after
            .as_ref()
            .is_none_or(|cursor| cursor.order() == self.order)
    }

    pub fn is_after_cursor(&self, job: &JobRecord) -> bool {
        let Some(cursor) = &self.after else {
            return true;
        };
        let at = JobCursor::after(job, self.order);
        self.order.place(&at, cursor) == Some(Ordering::Greater)
    }
}

impl JobCursor {
    pub fn after(job: &JobRecord, order: JobOrder) -> Self {
        Self {
            id: job.id,
            key: SortKey::of(order.by, job),
            direction: order.direction,
        }
    }

    pub fn order(&self) -> JobOrder {
        JobOrder {
            by: self.key.by(),
            direction: self.direction,
        }
    }
}

/// Leaves out a piece checksum the job stopped checking, as the job list
/// does; an algorithm no verifier computes counts as unverified.
pub fn checksum_rank(job: &JobRecord) -> u8 {
    let is_enforced = |checksum: &&Checksum| {
        let is_piece = matches!(checksum.scope, ChecksumScope::Range(_));
        !(is_piece && job.content.ignores_content_digest)
    };
    let enforced: Vec<&Checksum> = job.content.checksums.iter().filter(is_enforced).collect();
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
    pub fn place(self, at: &JobCursor, cursor: &JobCursor) -> Option<Ordering> {
        let ascending = at.key.compare(&cursor.key)?.then(at.id.cmp(&cursor.id));
        Some(match self.direction {
            Direction::Ascending => ascending,
            Direction::Descending => ascending.reverse(),
        })
    }

    pub fn compare(self, left: &JobRecord, right: &JobRecord) -> Ordering {
        let cursor = JobCursor::after(right, self);
        self.place(&JobCursor::after(left, self), &cursor)
            .expect("keys of one SortBy")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobMatch {
    /// Text without words matches no job.
    pub text: Option<SearchText>,
    pub states: Vec<JobState>,
    pub queue: Option<QueueId>,
    pub added: TimeRange,
    /// A job of unknown size is outside any bound.
    pub size: SizeRange,
    pub category: Option<String>,
    pub ids: Vec<JobId>,
    /// Read as a range of the primary key.
    pub id_prefix: Option<IdPrefix>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeRange {
    pub since: Option<Timestamp>,
    pub before: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeRange {
    pub min: Option<u64>,
    pub max: Option<u64>,
}

impl SizeRange {
    pub fn is_bounded(self) -> bool {
        self.min.is_some() || self.max.is_some()
    }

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

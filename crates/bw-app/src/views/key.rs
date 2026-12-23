//! What a view sorts by, and the key each member sorts at in it.

use std::cmp::Ordering;

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobOrder, JobRecord};

/// The jobs a view holds and their order: `job.list`'s query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewQuery {
    pub filter: JobMatch,
    pub sort: ViewSort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSort {
    /// A value the store holds, in `job.list`'s order.
    Stored(JobOrder),
    /// A value that changes as jobs run; each member's is frozen.
    Live(LiveSort),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveSort {
    pub by: LiveBy,
    pub direction: Direction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveBy {
    Progress,
    Speed,
    Eta,
    Connections,
}

/// A job a view takes in whole, on opening or a new query: the job, and
/// under a live sort its value now, as a number that grows with the
/// value.
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    pub job: &'a JobRecord,
    pub live: u64,
}

/// Where a member sorts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// At its stored key, as `job.list` orders it.
    Stored(JobCursor),
    /// Came to match under a live sort: before every frozen key, the
    /// latest first.
    Late { seq: u64, id: JobId },
    /// At the live value it had when the sort was chosen.
    Frozen { value: u64, id: JobId },
}

impl Entry {
    pub(super) fn id(&self) -> JobId {
        match self {
            Self::Stored(cursor) => cursor.id,
            Self::Late { id, .. } | Self::Frozen { id, .. } => *id,
        }
    }

    /// Where `member` sorts under `sort` when it is taken in whole.
    pub(super) fn of(sort: ViewSort, member: Member<'_>) -> Self {
        match sort {
            ViewSort::Stored(order) => Self::Stored(JobCursor::after(member.job, order)),
            ViewSort::Live(_) => Self::Frozen {
                value: member.live,
                id: member.job.id,
            },
        }
    }
}

impl ViewSort {
    pub(super) fn is_live(self) -> bool {
        matches!(self, Self::Live(_))
    }

    pub(super) fn compare(self, left: &Entry, right: &Entry) -> Ordering {
        match self {
            Self::Stored(order) => match (left, right) {
                (Entry::Stored(left), Entry::Stored(right)) => {
                    order.place(left, right).expect("keys of the view's sort")
                }
                _ => unreachable!("a stored sort holds stored keys"),
            },
            Self::Live(live) => compare_live(live.direction, left, right),
        }
    }
}

fn compare_live(direction: Direction, left: &Entry, right: &Entry) -> Ordering {
    let rank = |entry: &Entry| match entry {
        Entry::Late { seq, id } => (0, u64::MAX - seq, *id),
        Entry::Frozen { value, id } => (1, *value, *id),
        Entry::Stored(_) => unreachable!("a live sort holds live keys"),
    };
    let (left, right) = (rank(left), rank(right));
    let is_late = left.0 == 0 || right.0 == 0;
    match direction {
        Direction::Descending if !is_late => right.cmp(&left),
        _ => left.cmp(&right),
    }
}

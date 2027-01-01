use std::cmp::Ordering;

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobOrder, JobRecord};
use bw_core::time::Timestamp;

const PPM: u128 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewQuery {
    pub filter: JobMatch,
    pub sort: ViewSort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewSort {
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub bytes_per_second: u64,
    pub connections: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    pub job: &'a JobRecord,
    pub reading: Option<Reading>,
}

/// Under a live sort the variants rank in the order they are declared in,
/// whatever the direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Stored(JobCursor),
    /// Came to match after the sort froze: the latest arrival first.
    Arrived {
        seq: u64,
        id: JobId,
    },
    Known {
        value: u64,
        added: Timestamp,
        id: JobId,
    },
    Unknown {
        added: Timestamp,
        id: JobId,
    },
}

impl Entry {
    pub(super) fn id(&self) -> JobId {
        match self {
            Self::Stored(cursor) => cursor.id,
            Self::Arrived { id, .. } | Self::Known { id, .. } | Self::Unknown { id, .. } => *id,
        }
    }

    pub(super) fn of(sort: ViewSort, member: Member<'_>) -> Self {
        let job = member.job;
        let live = match sort {
            ViewSort::Stored(order) => return Self::Stored(JobCursor::after(job, order)),
            ViewSort::Live(live) => live,
        };
        let (added, id) = (job.status.created_at, job.id);
        match live.by.value(member) {
            Some(value) => Self::Known { value, added, id },
            None => Self::Unknown { added, id },
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Stored(_) => unreachable!("a live sort holds live keys"),
            Self::Arrived { .. } => 0,
            Self::Known { .. } => 1,
            Self::Unknown { .. } => 2,
        }
    }

    fn newest_first(&self, other: &Self) -> Ordering {
        let tie = |entry: &Self| match entry {
            Self::Known { added, id, .. } | Self::Unknown { added, id } => (*added, *id),
            _ => unreachable!("only known and unknown keys tie"),
        };
        tie(other).cmp(&tie(self))
    }
}

impl LiveBy {
    fn value(self, member: Member<'_>) -> Option<u64> {
        let job = member.job;
        let reading = member.reading;
        match self {
            Self::Progress => progress(job),
            Self::Speed => reading.map(|reading| reading.bytes_per_second),
            Self::Eta => {
                let speed = reading?.bytes_per_second;
                let size = job.content.total_bytes?;
                let left = size - job.content.completed_bytes.min(size);
                let has_left = left > 0;
                (has_left && speed > 0).then(|| left / speed)
            }
            Self::Connections => reading.map(|reading| u64::from(reading.connections)),
        }
    }
}

/// A size of 0 is none until the job completes and the whole once it has.
fn progress(job: &JobRecord) -> Option<u64> {
    let size = u128::from(job.content.total_bytes?);
    let is_complete = matches!(job.status.state, State::Complete);
    let parts = match (size, is_complete) {
        (0, true) => PPM,
        (0, false) => 0,
        _ => u128::from(job.content.completed_bytes).min(size) * PPM / size,
    };
    Some(u64::try_from(parts).expect("at most a million"))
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

/// Arrived, then known, then unknown; the direction turns only known
/// values around.
fn compare_live(direction: Direction, left: &Entry, right: &Entry) -> Ordering {
    let by_rank = left.rank().cmp(&right.rank());
    by_rank.then_with(|| match (left, right) {
        (Entry::Arrived { seq: left, .. }, Entry::Arrived { seq: right, .. }) => right.cmp(left),
        (Entry::Known { value: low, .. }, Entry::Known { value: high, .. }) => {
            let by_value = match direction {
                Direction::Ascending => low.cmp(high),
                Direction::Descending => high.cmp(low),
            };
            by_value.then_with(|| left.newest_first(right))
        }
        _ => left.newest_first(right),
    })
}

//! A view's selection: the ways it changes, the facts its totals take
//! from each selected job, the totals the details pane and the removal
//! dialog show, and the selection read a page at a time.

use std::fmt;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::JobState;
use bw_core::ports::JobRecord;

/// A `{ ids }` target names at least one job and at most this many.
pub const MAX_IDS: usize = 1_000;

/// A page of the selection holds at least one id and at most this many.
pub const MAX_PAGE: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectOp {
    Set,
    Add,
    Remove,
    Toggle,
}

/// The rows a [`SelectOp`] acts on, resolved by job ids in the view's
/// order when the view reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The jobs named that the view holds; the rest are left out.
    Ids(SelectIds),
    /// Every row from one job to the other in the view's order, outside
    /// rows included, both ends too; nothing when an end is not a row.
    Range {
        from: JobId,
        to: JobId,
    },
    /// Every member.
    All,
    None,
}

/// The ids of a `{ ids }` target: 1 to [`MAX_IDS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectIds(Vec<JobId>);

impl SelectIds {
    pub fn new(ids: Vec<JobId>) -> Result<Self, IdCountError> {
        let is_counted = (1..=MAX_IDS).contains(&ids.len());
        if !is_counted {
            return Err(IdCountError { count: ids.len() });
        }
        Ok(Self(ids))
    }

    pub fn ids(&self) -> &[JobId] {
        &self.0
    }
}

/// A `{ ids }` target named no job, or more than [`MAX_IDS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdCountError {
    pub count: usize,
}

impl fmt::Display for IdCountError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.count;
        write!(
            formatter,
            "selecting by ids takes 1 to {MAX_IDS} ids, not {count}"
        )
    }
}

impl std::error::Error for IdCountError {}

/// How many ids a page of the selection holds at most: 1 to [`MAX_PAGE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageLimit(usize);

impl PageLimit {
    pub fn new(limit: usize) -> Result<Self, PageLimitError> {
        let is_bounded = (1..=MAX_PAGE).contains(&limit);
        if !is_bounded {
            return Err(PageLimitError { limit });
        }
        Ok(Self(limit))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

/// A page of the selection was asked for with no room, or more than
/// [`MAX_PAGE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageLimitError {
    pub limit: usize,
}

impl fmt::Display for PageLimitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let limit = self.limit;
        write!(
            formatter,
            "a page of the selection holds 1 to {MAX_PAGE} ids, not {limit}"
        )
    }
}

impl std::error::Error for PageLimitError {}

/// A page was asked for after a job that is no longer selected; the
/// reader starts again from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaleCursor {
    pub after: JobId,
}

impl fmt::Display for StaleCursor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let after = self.after;
        write!(
            formatter,
            "paging the selection after job {after}: it is no longer selected"
        )
    }
}

impl std::error::Error for StaleCursor {}

/// What the totals take from a selected job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    pub state: JobState,
    pub queue: QueueId,
    pub is_file_replaced: bool,
}

impl Facts {
    pub fn of(job: &JobRecord) -> Self {
        Self {
            total_bytes: job.total_bytes,
            completed_bytes: job.completed_bytes,
            state: JobState::from(job.state),
            queue: job.queue,
            is_file_replaced: job.is_file_replaced,
        }
    }
}

/// What a selection adds up to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub count: u64,
    /// The selected members.
    pub match_count: u64,
    /// The selected jobs that no longer match.
    pub outside_count: u64,
    /// The sizes of the selected jobs whose size is known, at most
    /// `u64::MAX`.
    pub total_bytes: u64,
    /// The bytes done of the selected jobs whose size is known, at most
    /// `u64::MAX`.
    pub completed_bytes: u64,
    /// The selected jobs whose file another download replaced.
    pub replaced_count: u64,
    /// The selected jobs in each state that has one, in a job's life order.
    pub states: Vec<(JobState, u64)>,
    /// The selected jobs in each queue that has one, by queue id.
    pub queues: Vec<(QueueId, u64)>,
}

/// What the totals hold that was not yet told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TotalsNews {
    None,
    /// Only `total_bytes` or `completed_bytes` changed, which the caller
    /// may hold back and tell less often.
    BytesOnly,
    /// A count, a state, a queue, or a replaced file changed.
    Other,
}

impl Totals {
    /// What `self` tells that `told` did not.
    pub(super) fn news_since(&self, told: &Self) -> TotalsNews {
        let counts = |totals: &Self| (totals.count, totals.outside_count, totals.replaced_count);
        let is_counted = counts(self) != counts(told);
        let is_spread = self.states != told.states || self.queues != told.queues;
        if is_counted || is_spread {
            return TotalsNews::Other;
        }
        if self.bytes() != told.bytes() {
            return TotalsNews::BytesOnly;
        }
        TotalsNews::None
    }

    fn bytes(&self) -> (u64, u64) {
        (self.total_bytes, self.completed_bytes)
    }
}

/// A page of the selection in the view's order, outside rows first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedPage {
    pub ids: Vec<JobId>,
    /// The cursor for the next page: the last id given, when more follow.
    pub next: Option<JobId>,
}

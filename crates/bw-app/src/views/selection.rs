use std::fmt;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::JobState;
use bw_core::ports::JobRecord;

pub const MAX_IDS: usize = 1_000;

pub const MAX_PAGE: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectOp {
    Set,
    Add,
    Remove,
    Toggle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Ids(SelectIds),
    Range { from: JobId, to: JobId },
    All,
    None,
}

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
            total_bytes: job.content.total_bytes,
            completed_bytes: job.content.completed_bytes,
            state: JobState::from(job.status.state),
            queue: job.queue,
            is_file_replaced: job.placement.is_file_replaced,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub count: u64,
    pub match_count: u64,
    pub outside_count: u64,
    pub total_bytes: u64,
    pub completed_bytes: u64,
    pub replaced_count: u64,
    pub states: Vec<(JobState, u64)>,
    pub queues: Vec<(QueueId, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TotalsNews {
    None,
    /// The caller may hold this back and tell it less often.
    BytesOnly,
    Other,
}

impl Totals {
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedPage {
    pub ids: Vec<JobId>,
    pub next: Option<JobId>,
}

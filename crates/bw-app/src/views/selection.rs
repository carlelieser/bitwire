//! A view's selection: the ways it changes, and the totals the details
//! pane and the removal dialog show.

use std::fmt;

use bw_core::ids::JobId;
use bw_core::job::JobState;
use bw_core::ports::JobRecord;

/// A `{ ids }` target names at least one job and at most this many.
pub const MAX_IDS: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectOp {
    Set,
    Add,
    Remove,
    Toggle,
}

/// The rows a [`SelectOp`] acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// These jobs, the ones the view holds among them.
    Ids(Vec<JobId>),
    /// Every row from one job to another in the view's order now, outside
    /// rows included, both ends too.
    Range { from: JobId, to: JobId },
    /// Every member now.
    All,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectError {
    /// `{ ids }` named no job, or more than [`MAX_IDS`].
    IdCount(usize),
    /// An end of a range is not a row of the view.
    NotInView(JobId),
}

impl fmt::Display for SelectError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IdCount(count) => write!(formatter, "a selection names 1 to {MAX_IDS} jobs, not {count}"),
            Self::NotInView(id) => write!(formatter, "job {id} is not in the list"),
        }
    }
}

impl std::error::Error for SelectError {}

/// What a selection adds up to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Totals {
    pub count: u64,
    /// The selected members.
    pub match_count: u64,
    /// The selected jobs that no longer match.
    pub outside_count: u64,
    /// `None` when a selected job's size is unknown.
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    /// How many selected jobs are in each state, in [rank](JobState::rank)
    /// order, states without one left out.
    pub states: Vec<(JobState, u64)>,
}

/// What the totals take from a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Facts {
    total_bytes: Option<u64>,
    completed_bytes: u64,
    state: JobState,
}

impl Facts {
    pub(super) fn of(job: &JobRecord) -> Self {
        Self {
            total_bytes: job.total_bytes,
            completed_bytes: job.completed_bytes,
            state: JobState::from(job.state),
        }
    }
}

/// The selected jobs' facts summed, kept as they come and go.
#[derive(Clone, Debug, Default)]
pub(super) struct Sums {
    count: u64,
    unknown_sizes: u64,
    total_bytes: u64,
    completed_bytes: u64,
    states: [u64; 10],
}

impl Sums {
    pub(super) fn add(&mut self, facts: Facts) {
        self.count += 1;
        self.unknown_sizes += u64::from(facts.total_bytes.is_none());
        self.total_bytes += facts.total_bytes.unwrap_or(0);
        self.completed_bytes += facts.completed_bytes;
        self.states[usize::from(facts.state.rank())] += 1;
    }

    pub(super) fn take(&mut self, facts: Facts) {
        self.count -= 1;
        self.unknown_sizes -= u64::from(facts.total_bytes.is_none());
        self.total_bytes -= facts.total_bytes.unwrap_or(0);
        self.completed_bytes -= facts.completed_bytes;
        self.states[usize::from(facts.state.rank())] -= 1;
    }

    pub(super) fn totals(&self, outside_count: u64) -> Totals {
        let states = (0..=9u8)
            .filter_map(JobState::from_rank)
            .map(|state| (state, self.states[usize::from(state.rank())]))
            .filter(|(_, count)| *count > 0)
            .collect();
        Totals {
            count: self.count,
            match_count: self.count - outside_count,
            outside_count,
            total_bytes: (self.unknown_sizes == 0).then_some(self.total_bytes),
            completed_bytes: self.completed_bytes,
            states,
        }
    }
}

//! A view's selection: the ways it changes, the facts its totals take
//! from each selected job, and the totals the details pane and the
//! removal dialog show.

use std::collections::BTreeMap;
use std::fmt;

use bw_core::ids::{JobId, QueueId};
use bw_core::job::JobState;
use bw_core::ports::JobRecord;

/// A `{ ids }` target names at least one job and at most this many.
pub const MAX_IDS: usize = 1_000;

/// How many states a job can be in, one rank each.
const STATES: usize = 10;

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
    /// The sizes of the selected jobs whose size is known.
    pub total_bytes: u64,
    /// The bytes done of the selected jobs whose size is known.
    pub completed_bytes: u64,
    /// The selected jobs whose file another download replaced.
    pub replaced_count: u64,
    /// The selected jobs in each state that has one, in a job's life order.
    pub states: Vec<(JobState, u64)>,
    /// The selected jobs in each queue that has one, by queue id.
    pub queues: Vec<(QueueId, u64)>,
}

/// The selected jobs' facts summed, kept by delta as they come and go.
#[derive(Clone, Debug, Default)]
pub(super) struct Sums {
    count: u64,
    total_bytes: u64,
    completed_bytes: u64,
    replaced_count: u64,
    states: [u64; STATES],
    queues: BTreeMap<QueueId, u64>,
}

impl Sums {
    pub(super) fn add(&mut self, facts: Facts) {
        self.count += 1;
        if let Some(size) = facts.total_bytes {
            self.total_bytes += size;
            self.completed_bytes += facts.completed_bytes;
        }
        self.replaced_count += u64::from(facts.is_file_replaced);
        self.states[usize::from(facts.state.rank())] += 1;
        *self.queues.entry(facts.queue).or_default() += 1;
    }

    pub(super) fn take(&mut self, facts: Facts) {
        self.count -= 1;
        if let Some(size) = facts.total_bytes {
            self.total_bytes -= size;
            self.completed_bytes -= facts.completed_bytes;
        }
        self.replaced_count -= u64::from(facts.is_file_replaced);
        self.states[usize::from(facts.state.rank())] -= 1;
        let in_queue = self.queues.get_mut(&facts.queue).expect("a summed queue");
        *in_queue -= 1;
        if *in_queue == 0 {
            self.queues.remove(&facts.queue);
        }
    }

    pub(super) fn totals(&self, outside_count: u64) -> Totals {
        let ranks = (0..=u8::MAX).map_while(JobState::from_rank);
        let states = ranks
            .map(|state| (state, self.states[usize::from(state.rank())]))
            .filter(|(_, count)| *count > 0)
            .collect();
        Totals {
            count: self.count,
            match_count: self.count - outside_count,
            outside_count,
            total_bytes: self.total_bytes,
            completed_bytes: self.completed_bytes,
            replaced_count: self.replaced_count,
            states,
            queues: self.queues.iter().map(|(id, count)| (*id, *count)).collect(),
        }
    }
}

/// A page of the selection in the view's order, outside rows first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedPage {
    pub ids: Vec<JobId>,
    /// The cursor for the next page: the last id given, when more follow.
    pub next: Option<JobId>,
}

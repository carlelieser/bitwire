//! The selected jobs' facts as a view keeps them, packed (A-118 Q5), and
//! their sums, kept by delta as jobs come into the selection and leave it.

use std::collections::HashMap;

use bw_core::ids::QueueId;
use bw_core::job::JobState;

use super::selection::{Facts, Totals};

/// The size kept for a job whose size is unknown. The store holds sizes
/// up to `i64::MAX`, so no known size is this; that rests on the store's
/// clamp (bw-store-sqlite `to_sql_int`), and a known size of `u64::MAX`
/// from elsewhere would be read as unknown.
const UNKNOWN_SIZE: u64 = u64::MAX;

/// A selected job's facts, with its queue as an index into [`Queues`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kept {
    size: u64,
    completed_bytes: u64,
    queue: u32,
    state_rank: u8,
    is_file_replaced: bool,
}

const _: () = assert!(
    std::mem::size_of::<Kept>() <= 24,
    "a selected job keeps 24 bytes at most"
);

impl Kept {
    fn size(self) -> Option<u64> {
        (self.size != UNKNOWN_SIZE).then_some(self.size)
    }
}

/// The queues the selected jobs are in, each by a small index held while
/// a selected job is in it; so it holds at most as many queues as the
/// selected jobs are in at once, and an index freed is used again.
#[derive(Clone, Debug, Default)]
struct Queues {
    index: HashMap<QueueId, u32>,
    /// By index: the queue and how many selected jobs are in it.
    slots: Vec<Option<(QueueId, u64)>>,
    free: Vec<u32>,
}

impl Queues {
    /// Counts one more selected job in `queue`; returns its index.
    fn join(&mut self, queue: QueueId) -> u32 {
        let at = match self.index.get(&queue) {
            Some(at) => *at,
            None => self.open(queue),
        };
        let slot = self.slots[slot_of(at)].as_mut().expect("a held queue");
        slot.1 += 1;
        at
    }

    fn open(&mut self, queue: QueueId) -> u32 {
        let at = match self.free.pop() {
            Some(at) => at,
            None => {
                self.slots.push(None);
                u32::try_from(self.slots.len() - 1).expect("queues fit u32")
            }
        };
        self.slots[slot_of(at)] = Some((queue, 0));
        self.index.insert(queue, at);
        at
    }

    /// Counts one fewer selected job in the queue at `at`, and frees the
    /// index when none is left.
    fn leave(&mut self, at: u32) {
        let slot = &mut self.slots[slot_of(at)];
        let (queue, count) = slot.as_mut().expect("a held queue");
        *count -= 1;
        if *count > 0 {
            return;
        }
        self.index.remove(queue);
        *slot = None;
        self.free.push(at);
    }

    /// Each queue with a selected job, by queue id.
    fn counts(&self) -> Vec<(QueueId, u64)> {
        let mut counts: Vec<(QueueId, u64)> = self.slots.iter().flatten().copied().collect();
        counts.sort_unstable();
        counts
    }
}

/// `sum`, or `u64::MAX` when it is more.
fn saturated(sum: u128) -> u64 {
    u64::try_from(sum).unwrap_or(u64::MAX)
}

fn slot_of(at: u32) -> usize {
    usize::try_from(at).expect("an index fits usize")
}

/// The selected jobs' facts summed. The byte sums are exact, so taking a
/// job out always undoes adding it; they are cut to `u64` only when read.
#[derive(Clone, Debug, Default)]
pub(super) struct Sums {
    count: u64,
    total_bytes: u128,
    completed_bytes: u128,
    replaced_count: u64,
    states: [u64; JobState::COUNT],
    queues: Queues,
}

impl Sums {
    /// Adds a job with `facts`; returns them as kept.
    pub(super) fn add(&mut self, facts: Facts) -> Kept {
        let kept = Kept {
            size: facts.total_bytes.unwrap_or(UNKNOWN_SIZE),
            completed_bytes: facts.completed_bytes,
            queue: self.queues.join(facts.queue),
            state_rank: facts.state.rank(),
            is_file_replaced: facts.is_file_replaced,
        };
        self.count += 1;
        if let Some(size) = kept.size() {
            self.total_bytes += u128::from(size);
            self.completed_bytes += u128::from(kept.completed_bytes);
        }
        self.replaced_count += u64::from(kept.is_file_replaced);
        self.states[usize::from(kept.state_rank)] += 1;
        kept
    }

    pub(super) fn take(&mut self, kept: Kept) {
        self.count -= 1;
        if let Some(size) = kept.size() {
            self.total_bytes -= u128::from(size);
            self.completed_bytes -= u128::from(kept.completed_bytes);
        }
        self.replaced_count -= u64::from(kept.is_file_replaced);
        self.states[usize::from(kept.state_rank)] -= 1;
        self.queues.leave(kept.queue);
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
            total_bytes: saturated(self.total_bytes),
            completed_bytes: saturated(self.completed_bytes),
            replaced_count: self.replaced_count,
            states,
            queues: self.queues.counts(),
        }
    }
}

//! The changes a view sends: positional ops gathered until they are taken,
//! and a reset in their place once there are too many.

use std::collections::HashSet;

use bw_core::ids::JobId;

use super::selection::{Totals, TotalsNews};

/// A batch of more ops than this is sent as a reset.
pub const MAX_OPS: usize = 1_000;

/// One change to the rows a view shows, at indexes in the list as the op
/// before it left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Insert {
        at: usize,
        id: JobId,
    },
    Remove {
        at: usize,
    },
    /// Taken out at `from`, then put in at `to`.
    Move {
        from: usize,
        to: usize,
    },
}

/// What a view sends when its changes are taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Emitted {
    /// `view.changed`: `ops` turn version `base` into `version`.
    /// `entered` are the rows in the window after it that were not in it
    /// before, and `changed` the rows in it before and after that it read,
    /// moved or not; each in window order. `selection` is
    /// the totals now, and `news` what they hold that was not told before.
    Changed {
        base: u64,
        version: u64,
        ops: Vec<Op>,
        entered: Vec<JobId>,
        changed: Vec<JobId>,
        selection: Totals,
        news: TotalsNews,
    },
    /// `view.reset`: the rows are to be read again, at `version`, with
    /// the selection's totals.
    Reset { version: u64, selection: Totals },
}

/// The ops gathered since the last change was taken.
#[derive(Debug, Default)]
pub(super) struct Pending {
    ops: Vec<Op>,
    /// The jobs read that the view still holds.
    read: HashSet<JobId>,
    is_reset: bool,
}

/// What [`Pending::take`] found.
pub(super) enum Batch {
    Ops { ops: Vec<Op>, read: HashSet<JobId> },
    Reset,
}

impl Pending {
    pub(super) fn push(&mut self, op: Op) {
        if self.is_reset {
            return;
        }
        if self.ops.len() == MAX_OPS {
            self.reset();
            return;
        }
        self.ops.push(op);
    }

    pub(super) fn read(&mut self, id: JobId) {
        if !self.is_reset {
            self.read.insert(id);
        }
    }

    pub(super) fn reset(&mut self) {
        self.ops = Vec::new();
        self.read = HashSet::new();
        self.is_reset = true;
    }

    /// The ops and the jobs read, as [`take`](Self::take) would give
    /// them; `None` when a reset is pending.
    pub(super) fn peek(&self) -> Option<(&[Op], &HashSet<JobId>)> {
        (!self.is_reset).then_some((self.ops.as_slice(), &self.read))
    }

    pub(super) fn take(&mut self) -> Batch {
        let pending = std::mem::take(self);
        if pending.is_reset {
            return Batch::Reset;
        }
        Batch::Ops {
            ops: pending.ops,
            read: pending.read,
        }
    }
}

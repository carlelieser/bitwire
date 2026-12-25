use std::collections::HashSet;

use bw_core::ids::JobId;

use super::selection::{Totals, TotalsNews};

pub const MAX_OPS: usize = 1_000;

/// Indexes are in the list as the op before it left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Insert {
        at: usize,
        id: JobId,
    },
    Remove {
        at: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Emitted {
    Changed {
        base: u64,
        version: u64,
        ops: Vec<Op>,
        entered: Vec<JobId>,
        changed: Vec<JobId>,
        selection: Totals,
        news: TotalsNews,
    },
    Reset { version: u64, selection: Totals },
}

#[derive(Debug, Default)]
pub(super) struct Pending {
    ops: Vec<Op>,
    read: HashSet<JobId>,
    is_reset: bool,
}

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

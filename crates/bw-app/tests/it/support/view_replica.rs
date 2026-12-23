//! The model's check: the client replica takes each emitted change, and
//! must then equal the oracle, with the rows that changed in place told.

use std::collections::HashSet;

use bw_app::views::{Emitted, Op};
use bw_core::ids::JobId;

use super::view_model::Model;

/// A step that must end in a reset: more than `MAX_OPS` ops in one batch.
pub const FLOOD: &str = "flood";

impl Model {
    /// Takes the view's change, applies it to the replica, and compares
    /// the replica with the oracle.
    pub fn check(&mut self, step: &str) {
        let at = &format!("seed {}, {step}", self.seed());
        let before: HashSet<JobId> = self.replica.iter().copied().collect();
        match self.view.take() {
            Some(Emitted::Reset { version }) => self.reset(at, step, version),
            change => {
                assert_ne!(step, FLOOD, "{at}: no reset");
                let (placed, changed) = self.apply(at, change);
                self.in_place(at, &before, (&placed, changed.as_slice()));
            }
        }
        self.touched.clear();
        let shown = self.shown();
        assert_eq!(self.replica, shown, "{at}: the replica");
        assert_eq!(self.view.total(), shown.len(), "{at}: total");
        assert_eq!(self.view.version(), self.version, "{at}: version");
    }

    fn reset(&mut self, at: &str, step: &str, version: u64) {
        assert_eq!(version, self.version + 1, "{at}: a reset's version");
        self.count("reset");
        if step == FLOOD {
            self.count("oversized batch");
        }
        self.version = version;
        self.replica = self.view.rows(0, usize::MAX);
    }

    /// Applies a change; returns the jobs its ops put in or moved, and the
    /// rows it says changed in place.
    fn apply(&mut self, at: &str, change: Option<Emitted>) -> (HashSet<JobId>, Vec<JobId>) {
        let Some(Emitted::Changed {
            base,
            version,
            ops,
            changed,
        }) = change
        else {
            return (HashSet::new(), Vec::new());
        };
        assert_eq!(base, self.version, "{at}: a change's base");
        assert_eq!(version, base + 1, "{at}: a change's version");
        assert!(!ops.is_empty() || !changed.is_empty(), "{at}: an empty change");
        self.version = version;
        let placed = ops.iter().filter_map(|op| self.apply_op(at, *op)).collect();
        (placed, changed)
    }

    fn apply_op(&mut self, at: &str, op: Op) -> Option<JobId> {
        let len = self.replica.len();
        match op {
            Op::Insert { at: index, id } => {
                assert!(index <= len, "{at}: {op:?} past the end");
                self.replica.insert(index, id);
                Some(id)
            }
            Op::Remove { at: index } => {
                assert!(index < len, "{at}: {op:?} past the end");
                self.replica.remove(index);
                None
            }
            Op::Move { from, to } => {
                let is_inside = from < len && to < len;
                assert!(is_inside, "{at}: {op:?} past the end");
                let id = self.replica.remove(from);
                self.replica.insert(to, id);
                Some(id)
            }
        }
    }

    /// `changed` holds only touched rows of the window, in order, and every
    /// touched row that stayed in it without an op.
    fn in_place(&mut self, at: &str, before: &HashSet<JobId>, told: (&HashSet<JobId>, &[JobId])) {
        let (placed, changed) = told;
        let touched = &self.touched;
        let (offset, count) = self.window;
        let shown = self.shown();
        let rows = shown.iter().skip(offset).take(count);
        let candidates: Vec<JobId> = rows.filter(|id| touched.contains(id)).copied().collect();
        let kept: Vec<JobId> = candidates
            .iter()
            .filter(|id| changed.contains(id))
            .copied()
            .collect();
        assert_eq!(kept, changed, "{at}: only touched rows of the window, in order");
        let stayed = candidates
            .iter()
            .filter(|id| before.contains(id) && !placed.contains(id));
        for id in stayed {
            assert!(changed.contains(id), "{at}: {id:?} changed in place untold");
        }
        if !changed.is_empty() {
            self.count("in place");
        }
    }
}

use std::collections::HashSet;

use bw_app::views::{Emitted, Op};
use bw_core::ids::JobId;

use super::view_model::Model;

pub const FLOOD: &str = "flood";

struct Told {
    entered: Vec<JobId>,
    changed: Vec<JobId>,
}

impl Model {
    pub fn check(&mut self, step: &str) {
        let change = self.view.take();
        self.receive(step, change);
    }

    pub fn receive(&mut self, step: &str, change: Option<Emitted>) {
        let at = &format!("seed {}, {step}", self.seed());
        let before = self.in_window(&self.replica);
        match change {
            Some(Emitted::Reset { version, .. }) => self.reset(at, step, version),
            change => {
                assert_ne!(step, FLOOD, "{at}: no reset");
                let told = self.apply(at, change);
                self.check_told(at, &before, told);
            }
        }
        self.touched.clear();
        self.matched.clear();
        let shown = self.shown();
        assert_eq!(self.replica, shown, "{at}: the replica");
        assert_eq!(self.view.total(), shown.len(), "{at}: total");
        assert_eq!(self.view.version(), self.version, "{at}: version");
    }

    pub fn in_window(&self, list: &[JobId]) -> Vec<JobId> {
        let (offset, count) = self.window;
        list.iter().skip(offset).take(count).copied().collect()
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

    fn apply(&mut self, at: &str, change: Option<Emitted>) -> Told {
        let Some(Emitted::Changed {
            base,
            version,
            ops,
            entered,
            changed,
            ..
        }) = change
        else {
            return Told {
                entered: Vec::new(),
                changed: Vec::new(),
            };
        };
        assert_eq!(base, self.version, "{at}: a change's base");
        assert_eq!(version, base + 1, "{at}: a change's version");
        let is_empty = ops.is_empty() && entered.is_empty();
        assert!(!is_empty || !changed.is_empty(), "{at}: an empty change");
        self.version = version;
        for op in ops {
            self.apply_op(at, op);
        }
        Told { entered, changed }
    }

    fn apply_op(&mut self, at: &str, op: Op) {
        let len = self.replica.len();
        match op {
            Op::Insert { at: index, id } => {
                assert!(index <= len, "{at}: {op:?} past the end");
                self.replica.insert(index, id);
            }
            Op::Remove { at: index } => {
                assert!(index < len, "{at}: {op:?} past the end");
                self.replica.remove(index);
            }
            Op::Move { from, to } => {
                let is_inside = from < len && to < len;
                assert!(is_inside, "{at}: {op:?} past the end");
                let id = self.replica.remove(from);
                self.replica.insert(to, id);
            }
        }
    }

    fn check_told(&mut self, at: &str, before: &[JobId], told: Told) {
        let was_in: HashSet<&JobId> = before.iter().collect();
        let now = self.in_window(&self.shown());
        let (stayed, entered): (Vec<JobId>, Vec<JobId>) = now.into_iter().partition(|id| was_in.contains(id));
        let matched = &self.matched;
        let changed: Vec<JobId> = stayed.into_iter().filter(|id| matched.contains(id)).collect();
        assert_eq!(told.entered, entered, "{at}: entered");
        assert_eq!(told.changed, changed, "{at}: changed");
        if !changed.is_empty() {
            self.count("changed in window");
        }
        if !entered.is_empty() {
            self.count("entered");
        }
    }
}

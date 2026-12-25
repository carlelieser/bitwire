//! `view.update`: a new query, or the same live sort chosen again, takes
//! every member in whole and keeps the selection. Selected jobs it does
//! not match become outside rows; outside jobs it matches rejoin.

use std::collections::HashMap;

use bw_core::ids::JobId;

use super::{Keys, View};
use crate::views::key::{Entry, Member, ViewQuery};
use crate::views::order::Order;

impl View {
    /// Whether `query` leaves the view as it is: the same query with a
    /// stored sort. A live sort takes every member's value again.
    pub fn is_unchanged_by(&self, query: &ViewQuery) -> bool {
        !query.sort.is_live() && *query == self.query
    }

    /// Takes `query` and `members`, the jobs it matches now, and makes the
    /// next change a reset; returns false, changing nothing, when
    /// [`is_unchanged_by`](Self::is_unchanged_by).
    pub fn update(&mut self, query: ViewQuery, members: &[Member<'_>]) -> bool {
        if self.is_unchanged_by(&query) {
            return false;
        }
        let keys = Keys::of(query.sort, members, |id| self.is_selected(id));
        self.reload(query, keys);
        true
    }

    /// Takes `query` and `keys`, those of the jobs it matches now, in
    /// whole, whatever the view held, and makes the next change a reset.
    pub(crate) fn reload(&mut self, query: ViewQuery, keys: Keys) {
        let shown = self.rows(0, usize::MAX);
        let selected_rows: Vec<JobId> = shown.into_iter().filter(|id| self.is_selected(*id)).collect();
        self.query = query;
        self.take_in(keys.entries);
        self.outside = Order::default();
        self.left = HashMap::new();
        self.leaving = None;
        let unmatched: Vec<JobId> = selected_rows
            .into_iter()
            .filter(|id| !self.held.contains_key(id))
            .collect();
        unmatched.into_iter().for_each(|id| self.put_last_outside(id));
        for (id, facts) in keys.facts {
            self.note_facts(id, facts);
        }
        self.pending.reset();
    }

    /// Makes the jobs of `held` the view's members, each at its key.
    pub(super) fn take_in(&mut self, held: HashMap<JobId, Entry>) {
        let sort = self.query.sort;
        let mut entries: Vec<Entry> = held.values().cloned().collect();
        entries.sort_by(|left, right| sort.compare(left, right));
        self.members = Order::from_sorted(entries);
        self.held = held;
    }
}

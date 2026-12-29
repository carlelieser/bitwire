use std::collections::HashMap;

use bw_core::ids::JobId;

use super::{Keys, View};
use crate::views::key::{Entry, Member, ViewQuery};
use crate::views::order::Order;

impl View {
    /// A live sort takes every member's value again, so only a stored sort
    /// leaves the view as it is.
    pub fn is_unchanged_by(&self, query: &ViewQuery) -> bool {
        !query.sort.is_live() && *query == self.query
    }

    pub fn update(&mut self, query: ViewQuery, members: &[Member<'_>]) -> bool {
        if self.is_unchanged_by(&query) {
            return false;
        }
        let keys = Keys::of(query.sort, members, |id| self.is_selected(id));
        self.reload(query, keys);
        true
    }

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

    pub(super) fn take_in(&mut self, held: HashMap<JobId, Entry>) {
        let sort = self.query.sort;
        let mut entries: Vec<Entry> = held.values().cloned().collect();
        entries.sort_by(|left, right| sort.compare(left, right));
        let ids: Vec<JobId> = entries.into_iter().map(|entry| entry.id()).collect();
        self.members = Order::from_sorted(ids);
        self.held = held;
    }
}

//! `view.update`: a new query, or the same live sort chosen again, takes
//! every member in whole.

use std::collections::HashMap;

use super::View;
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
        self.query = query;
        self.take_in(members);
        self.pending.reset();
        true
    }

    /// Makes `members` the view's members, at their keys now.
    pub(super) fn take_in(&mut self, members: &[Member<'_>]) {
        let sort = self.query.sort;
        let mut entries: Vec<Entry> = members.iter().map(|member| Entry::of(sort, *member)).collect();
        self.held = entries
            .iter()
            .map(|entry| (entry.id(), entry.clone()))
            .collect::<HashMap<_, _>>();
        entries.sort_by(|left, right| sort.compare(left, right));
        self.members = Order::from_sorted(entries);
    }
}

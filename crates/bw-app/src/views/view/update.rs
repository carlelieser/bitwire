//! `view.update`: a new query, or the same live sort chosen again, takes
//! every member in whole and keeps the selection. Selected jobs it does
//! not match become outside rows; outside jobs it matches rejoin.

use std::collections::HashMap;

use bw_core::ids::JobId;

use super::View;
use crate::views::key::{Entry, Member, ViewQuery};
use crate::views::order::Order;
use crate::views::selection::Facts;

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
        self.reload(query, members);
        true
    }

    /// Takes `query` and `members`, the jobs it matches now, in whole,
    /// whatever the view held, and makes the next change a reset.
    pub fn reload(&mut self, query: ViewQuery, members: &[Member<'_>]) {
        let shown = self.rows(0, usize::MAX);
        let selected_rows: Vec<JobId> = shown.into_iter().filter(|id| self.is_selected(*id)).collect();
        self.query = query;
        self.take_in(members);
        self.outside = Order::default();
        self.left = HashMap::new();
        self.leaving = None;
        let unmatched: Vec<JobId> = selected_rows
            .into_iter()
            .filter(|id| !self.held.contains_key(id))
            .collect();
        unmatched.into_iter().for_each(|id| self.put_last_outside(id));
        for member in members {
            self.note_facts(member.job.id, Facts::of(member.job));
        }
        self.pending.reset();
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

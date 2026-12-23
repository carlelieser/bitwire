//! `view.update`: a new query over the same selection. Selected jobs it
//! does not match become outside rows; outside jobs it matches rejoin.

use std::collections::HashMap;

use bw_core::ids::JobId;

use super::{Held, Place, View};
use crate::views::key::{Entry, Member, ViewQuery};
use crate::views::order::Order;
use crate::views::selection::{Facts, Sums};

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
        let shown = self.rows(0, self.outside.len() + self.members.len());
        let mut old = std::mem::take(&mut self.held);
        self.query = query;
        self.take_in(members);
        let leaving = shown.into_iter().filter(|id| self.selected.contains(id));
        let leaving: Vec<(JobId, Held)> = leaving
            .filter(|id| !self.held.contains_key(id))
            .map(|id| (id, old.remove(&id).expect("a held row")))
            .collect();
        for (id, held) in leaving {
            self.held.insert(id, held);
            self.put_outside(id);
        }
        self.sums = Sums::default();
        for id in &self.selected {
            self.sums.add(self.held[id].facts);
        }
        self.pending.reset();
        true
    }

    /// Makes `members` the view's members, at their keys now.
    pub(super) fn take_in(&mut self, members: &[Member<'_>]) {
        let sort = self.query.sort;
        self.held = HashMap::with_capacity(members.len());
        let mut entries = Vec::with_capacity(members.len());
        for member in members {
            let entry = Entry::of(sort, *member);
            let held = Held {
                place: Place::Member(entry.clone()),
                facts: Facts::of(member.job),
            };
            self.held.insert(member.job.id, held);
            entries.push(entry);
        }
        entries.sort_by(|left, right| sort.compare(left, right));
        self.members = Order::from_sorted(entries);
        self.outside = Order::default();
    }
}

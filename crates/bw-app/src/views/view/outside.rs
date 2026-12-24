//! The outside rows: selected jobs that no longer match, shown before the
//! members, by the batch they left in and, within one batch, in the order
//! they had among the members (A-10 (c)); and where any row is shown.

use std::cmp::Ordering;

use bw_core::ids::JobId;

use super::View;
use crate::views::key::{Entry, ViewSort};
use crate::views::selection::Totals;

/// Where an outside row sorts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Left {
    /// Grows with each batch rows leave in; a row placed by a new query
    /// has one of its own.
    batch: u64,
    /// Its key among the members as it left, under the view's sort; none
    /// for a row a new query placed.
    entry: Option<Entry>,
    id: JobId,
}

impl Left {
    pub(super) fn id(&self) -> JobId {
        self.id
    }

    fn compare(&self, other: &Self, sort: ViewSort) -> Ordering {
        let by_batch = self.batch.cmp(&other.batch);
        by_batch.then_with(|| match (&self.entry, &other.entry) {
            (Some(left), Some(right)) => sort.compare(left, right),
            _ => self.id.cmp(&other.id),
        })
    }
}

impl View {
    /// How many selected jobs the view shows that the query does not match.
    pub fn outside_count(&self) -> usize {
        self.outside.len()
    }

    pub fn is_selected(&self, id: JobId) -> bool {
        self.selected.contains_key(&id)
    }

    /// What the selection adds up to now.
    pub fn totals(&self) -> Totals {
        let outside = u64::try_from(self.outside.len()).expect("rows fit u64");
        self.sums.totals(outside)
    }

    /// Whether `id` is a row: a member or an outside row.
    pub(super) fn holds(&self, id: JobId) -> bool {
        self.held.contains_key(&id) || self.left.contains_key(&id)
    }

    /// The row's index, counting the outside rows first.
    pub(super) fn index(&self, id: JobId) -> Option<usize> {
        if let Some(left) = self.left.get(&id) {
            let sort = self.query.sort;
            return self.outside.index_of(left, |one, other| one.compare(other, sort));
        }
        let sort = self.query.sort;
        let at = self
            .members
            .index_of(self.held.get(&id)?, |left, right| sort.compare(left, right))?;
        Some(self.outside.len() + at)
    }

    /// Puts a selected member that stopped matching among the outside rows,
    /// with those leaving in the same batch by `entry`; returns its index.
    pub(super) fn put_outside(&mut self, entry: Entry) -> usize {
        let batch = match self.leaving {
            Some(batch) => batch,
            None => self.next_seq(),
        };
        self.leaving = Some(batch);
        self.place_outside(Left {
            batch,
            entry: Some(entry.clone()),
            id: entry.id(),
        })
    }

    /// Puts `id` last among the outside rows, as a new query places it.
    pub(super) fn put_last_outside(&mut self, id: JobId) {
        let batch = self.next_seq();
        self.place_outside(Left {
            batch,
            entry: None,
            id,
        });
    }

    fn place_outside(&mut self, left: Left) -> usize {
        let sort = self.query.sort;
        self.left.insert(left.id, left.clone());
        self.outside.insert(left, |one, other| one.compare(other, sort))
    }

    /// Takes the outside row out; returns the index it had.
    pub(super) fn take_outside(&mut self, id: JobId) -> Option<usize> {
        let left = self.left.remove(&id)?;
        let sort = self.query.sort;
        let at = self.outside.remove(&left, |one, other| one.compare(other, sort));
        Some(at.expect("an outside row is in the list"))
    }

    /// The totals, as told now.
    pub(super) fn tell(&mut self) -> Totals {
        self.told = self.totals();
        self.told.clone()
    }

    /// The totals when they changed since they were last told, as told now.
    pub(super) fn untold(&mut self) -> Option<Totals> {
        let totals = self.totals();
        if totals == self.told {
            return None;
        }
        Some(self.tell())
    }
}

//! `view.select`: an op on the rows a target names, resolved by job ids in
//! the view's order now, never by positions a client saw.

use std::collections::HashSet;

use bw_core::ids::JobId;

use super::{Place, View};
use crate::views::key::Entry;
use crate::views::selection::{MAX_IDS, SelectError, SelectOp, Target, Totals};

impl View {
    /// Applies `op` to `target`'s rows. Deselecting an outside row takes
    /// it out of the view.
    pub fn select(&mut self, op: SelectOp, target: &Target) -> Result<Totals, SelectError> {
        let rows = self.resolve(target)?;
        match op {
            SelectOp::Set => self.set(rows),
            SelectOp::Add => rows.into_iter().for_each(|id| self.choose(id)),
            SelectOp::Remove => rows.into_iter().for_each(|id| self.unchoose(id)),
            SelectOp::Toggle => rows.into_iter().for_each(|id| self.toggle(id)),
        }
        Ok(self.totals())
    }

    /// The held rows `target` names, each once.
    fn resolve(&self, target: &Target) -> Result<Vec<JobId>, SelectError> {
        match target {
            Target::Ids(ids) => {
                let is_counted = (1..=MAX_IDS).contains(&ids.len());
                if !is_counted {
                    return Err(SelectError::IdCount(ids.len()));
                }
                let mut seen = HashSet::new();
                let held = ids.iter().filter(|id| self.held.contains_key(id));
                Ok(held.filter(|id| seen.insert(**id)).copied().collect())
            }
            Target::Range { from, to } => self.range(*from, *to),
            Target::All => Ok(self.members.iter().map(Entry::id).collect()),
            Target::None => Ok(Vec::new()),
        }
    }

    fn range(&self, from: JobId, to: JobId) -> Result<Vec<JobId>, SelectError> {
        let start = self.index(from).ok_or(SelectError::NotInView(from))?;
        let end = self.index(to).ok_or(SelectError::NotInView(to))?;
        let (first, last) = (start.min(end), start.max(end));
        Ok(self.rows(first, last - first + 1))
    }

    fn set(&mut self, rows: Vec<JobId>) {
        let chosen: HashSet<JobId> = rows.iter().copied().collect();
        let mut dropped: Vec<JobId> = self.selected.difference(&chosen).copied().collect();
        dropped.sort_unstable();
        dropped.into_iter().for_each(|id| self.unchoose(id));
        rows.into_iter().for_each(|id| self.choose(id));
    }

    fn toggle(&mut self, id: JobId) {
        if self.is_selected(id) {
            self.unchoose(id);
        } else {
            self.choose(id);
        }
    }

    fn choose(&mut self, id: JobId) {
        if self.selected.insert(id) {
            self.sums.add(self.held[&id].facts);
        }
    }

    fn unchoose(&mut self, id: JobId) {
        if !self.selected.contains(&id) {
            return;
        }
        if matches!(self.held[&id].place, Place::Outside(_)) {
            return self.forget(id);
        }
        self.selected.remove(&id);
        self.sums.take(self.held[&id].facts);
    }
}

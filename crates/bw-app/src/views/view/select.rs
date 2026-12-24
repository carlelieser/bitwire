//! `view.select`: an op on the rows a target names, resolved by job ids in
//! the view's order now, never by positions a client saw; and the
//! selection read a page at a time.

use std::collections::{HashMap, HashSet};

use bw_core::ids::JobId;

use super::View;
use crate::views::selection::{Facts, PageLimit, SelectOp, SelectedPage, StaleCursor, Target, Totals};

/// How many rows a page of the selection reads at a time.
const SCAN: usize = 512;

impl View {
    /// The rows a select of `op` on `target` would select that are not
    /// selected now: those whose facts it needs, in the view's order.
    pub fn facts_wanted(&self, op: SelectOp, target: &Target) -> Vec<JobId> {
        if op == SelectOp::Remove {
            return Vec::new();
        }
        let rows = self.resolve(target).unwrap_or_default();
        rows.into_iter().filter(|id| !self.is_selected(*id)).collect()
    }

    /// Applies `op` to the rows `target` names now. A row comes into the
    /// selection with the facts `facts` gives for it, and is left out when
    /// it gives none. Deselecting an outside row takes it out of the view.
    /// Returns the totals, as told by the reply.
    pub fn select(
        &mut self,
        op: SelectOp,
        target: &Target,
        facts: impl Fn(JobId) -> Option<Facts>,
    ) -> Totals {
        if let Some(rows) = self.resolve(target) {
            match op {
                SelectOp::Set => self.set(rows, facts),
                SelectOp::Add => rows.into_iter().for_each(|id| self.choose(id, &facts)),
                SelectOp::Remove => rows.into_iter().for_each(|id| self.unchoose(id)),
                SelectOp::Toggle => rows.into_iter().for_each(|id| self.toggle(id, &facts)),
            }
        }
        self.tell()
    }

    /// Up to `limit` selected ids in the view's order, outside rows first,
    /// from the row after `after`, or from the top. Refused when `after`
    /// is no longer selected.
    pub fn selected_page(&self, after: Option<JobId>, limit: PageLimit) -> Result<SelectedPage, StaleCursor> {
        let limit = limit.get();
        let mut offset = match after {
            None => 0,
            Some(after) if !self.is_selected(after) => {
                return Err(StaleCursor { after });
            }
            Some(after) => self.index(after).expect("a selected job is a row") + 1,
        };
        let mut ids = Vec::new();
        while ids.len() <= limit {
            let rows = self.rows(offset, SCAN);
            if rows.is_empty() {
                break;
            }
            offset += rows.len();
            ids.extend(rows.into_iter().filter(|id| self.is_selected(*id)));
        }
        let is_more = ids.len() > limit;
        ids.truncate(limit);
        let next = is_more.then(|| *ids.last().expect("a page of more than none"));
        Ok(SelectedPage { ids, next })
    }

    /// The rows `target` names, each once, in the order it names them;
    /// `None` when a range's end is not a row.
    fn resolve(&self, target: &Target) -> Option<Vec<JobId>> {
        match target {
            Target::Ids(ids) => {
                let mut seen = HashSet::new();
                let held = ids.ids().iter().filter(|id| self.holds(**id));
                Some(held.filter(|id| seen.insert(**id)).copied().collect())
            }
            Target::Range { from, to } => {
                let (start, end) = (self.index(*from)?, self.index(*to)?);
                let first = start.min(end);
                Some(self.rows(first, start.max(end) - first + 1))
            }
            Target::All => Some(self.rows(self.outside.len(), self.members.len())),
            Target::None => Some(Vec::new()),
        }
    }

    /// Makes `rows` the selection: the outside rows it leaves out leave the
    /// view, in their order.
    fn set(&mut self, rows: Vec<JobId>, facts: impl Fn(JobId) -> Option<Facts>) {
        let chosen: HashSet<JobId> = rows.iter().copied().collect();
        let outside = self.rows(0, self.outside.len());
        let dropped = outside.into_iter().filter(|id| !chosen.contains(id));
        dropped.for_each(|id| self.forget(id));
        let selected = std::mem::take(&mut self.selected);
        let (kept, unselected): (HashMap<_, _>, HashMap<_, _>) =
            selected.into_iter().partition(|(id, _)| chosen.contains(id));
        unselected.into_values().for_each(|old| self.sums.take(old));
        self.selected = kept;
        rows.into_iter().for_each(|id| self.choose(id, &facts));
    }

    fn toggle(&mut self, id: JobId, facts: &impl Fn(JobId) -> Option<Facts>) {
        if self.is_selected(id) {
            self.unchoose(id);
        } else {
            self.choose(id, facts);
        }
    }

    fn choose(&mut self, id: JobId, facts: &impl Fn(JobId) -> Option<Facts>) {
        if self.is_selected(id) {
            return;
        }
        let Some(facts) = facts(id) else {
            return;
        };
        let kept = self.sums.add(facts);
        self.selected.insert(id, kept);
    }

    fn unchoose(&mut self, id: JobId) {
        if self.left.contains_key(&id) {
            return self.forget(id);
        }
        if let Some(old) = self.selected.remove(&id) {
            self.sums.take(old);
        }
    }
}

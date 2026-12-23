//! One open list's state (ADR-0013): its members in order, its version,
//! and the ops not yet sent.

mod refresh;
mod update;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::change::{Batch, Emitted, Op, Pending};
use super::key::{Entry, Member, ViewQuery};
use super::order::Order;

/// A job as a refresh read it now.
#[derive(Clone, Copy, Debug)]
pub enum Seen<'a> {
    /// It exists and the view's query matches it.
    Matched(&'a JobRecord),
    /// It exists and the query does not match it.
    Unmatched(&'a JobRecord),
    Gone(JobId),
}

#[derive(Debug)]
pub struct View {
    query: ViewQuery,
    members: Order<Entry>,
    /// Each member's entry, by id.
    held: HashMap<JobId, Entry>,
    version: u64,
    pending: Pending,
    seq: u64,
    /// The indexes of the rows the client reads job data for.
    window: Range<usize>,
}

impl View {
    /// The view of `query` over `members`, the jobs it matches, at version 1.
    pub fn open(query: ViewQuery, members: &[Member<'_>]) -> Self {
        let mut view = Self {
            query,
            members: Order::default(),
            held: HashMap::new(),
            version: 1,
            pending: Pending::default(),
            seq: 0,
            window: 0..0,
        };
        view.take_in(members);
        view
    }

    pub fn query(&self) -> &ViewQuery {
        &self.query
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// How many jobs the query matches.
    pub fn total(&self) -> usize {
        self.members.len()
    }

    /// The work its list has done since it was last built, in comparisons
    /// and blocks passed.
    pub fn work(&self) -> u64 {
        self.members.work()
    }

    /// Up to `count` rows from `offset` on.
    pub fn rows(&self, offset: usize, count: usize) -> Vec<JobId> {
        let members = self.members.range(offset, count);
        members.into_iter().map(Entry::id).collect()
    }

    /// Makes the `count` rows from `offset` on the ones whose changes in
    /// place are told.
    pub fn set_window(&mut self, offset: usize, count: usize) {
        self.window = offset..offset.saturating_add(count);
    }

    /// The change gathered since the last one taken, with the version it
    /// leads to; `None` when nothing in the list or its window changed.
    pub fn take(&mut self) -> Option<Emitted> {
        let (ops, changed) = match self.pending.take() {
            Batch::Reset => return Some(Emitted::Reset { version: self.bump() }),
            Batch::Ops { ops, in_place } => (ops, self.in_window(&in_place)),
        };
        if ops.is_empty() && changed.is_empty() {
            return None;
        }
        let base = self.version;
        let version = self.bump();
        Some(Emitted::Changed {
            base,
            version,
            ops,
            changed,
        })
    }

    fn bump(&mut self) -> u64 {
        self.version += 1;
        self.version
    }

    /// The members of `ids` in the window, in their order.
    fn in_window(&self, ids: &HashSet<JobId>) -> Vec<JobId> {
        let sort = self.query.sort;
        let mut found: Vec<(usize, JobId)> = ids
            .iter()
            .filter_map(|id| {
                let entry = self.held.get(id)?;
                let at = self
                    .members
                    .index_of(entry, |left, right| sort.compare(left, right));
                Some((at.expect("a held member is in the list"), *id))
            })
            .filter(|(at, _)| self.window.contains(at))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// Takes the member out; returns the index it had.
    fn take_out(&mut self, id: JobId) -> Option<usize> {
        let entry = self.held.remove(&id)?;
        let sort = self.query.sort;
        let at = self
            .members
            .remove(&entry, |left, right| sort.compare(left, right));
        Some(at.expect("a held member is in the list"))
    }

    /// Puts a member in at `entry`; returns its index.
    fn put_member(&mut self, entry: Entry) -> usize {
        let sort = self.query.sort;
        self.held.insert(entry.id(), entry.clone());
        self.members
            .insert(entry, |left, right| sort.compare(left, right))
    }

    /// Adds `op` to the change not yet taken.
    fn push(&mut self, op: Op) {
        self.pending.push(op);
    }
}

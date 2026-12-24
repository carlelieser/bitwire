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

/// What [`View::set_window`] found.
#[derive(Debug, PartialEq, Eq)]
pub struct Moved {
    /// The change that was pending, told against the old window.
    pub closed: Option<Emitted>,
    pub offset: usize,
    /// The new window's ids, in order.
    pub ids: Vec<JobId>,
    /// The ids in `ids` the old window did not show, in window order.
    pub entered: Vec<JobId>,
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
    /// The window's ids as the pending batch began.
    began: Vec<JobId>,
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
            began: Vec::new(),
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

    /// Takes the change pending against the window it was made in, then
    /// makes the `count` rows from `offset` on the window. The result holds
    /// that change, as [`take`](Self::take) gives it, and what a
    /// `view.window` reply needs: the new window's ids, and which of them
    /// the old window did not show.
    pub fn set_window(&mut self, offset: usize, count: usize) -> Moved {
        let closed = self.take();
        let shown: HashSet<JobId> = self.began.iter().copied().collect();
        self.window = offset..offset.saturating_add(count);
        self.began = self.window_rows();
        let ids = self.began.clone();
        let entered = ids.iter().copied().filter(|id| !shown.contains(id)).collect();
        Moved {
            closed,
            offset,
            ids,
            entered,
        }
    }

    /// The change gathered since the last one taken, with the version it
    /// leads to; `None` when nothing in the list or its window changed.
    pub fn take(&mut self) -> Option<Emitted> {
        let now = self.window_rows();
        let began = std::mem::replace(&mut self.began, now.clone());
        let (ops, matched) = match self.pending.take() {
            Batch::Reset => return Some(Emitted::Reset { version: self.bump() }),
            Batch::Ops { ops, matched } => (ops, matched),
        };
        let (entered, changed) = told(&began, now, &matched);
        let is_empty = ops.is_empty() && entered.is_empty();
        if is_empty && changed.is_empty() {
            return None;
        }
        let base = self.version;
        let version = self.bump();
        Some(Emitted::Changed {
            base,
            version,
            ops,
            entered,
            changed,
        })
    }

    fn window_rows(&self) -> Vec<JobId> {
        self.rows(self.window.start, self.window.len())
    }

    fn bump(&mut self) -> u64 {
        self.version += 1;
        self.version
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

/// The rows of the window `now` that were not in it as the batch `began`,
/// and those in it then and now that the batch read as matching; each in
/// window order.
fn told(began: &[JobId], now: Vec<JobId>, matched: &HashSet<JobId>) -> (Vec<JobId>, Vec<JobId>) {
    let was_in: HashSet<&JobId> = began.iter().collect();
    let (stayed, entered): (Vec<JobId>, Vec<JobId>) = now.into_iter().partition(|id| was_in.contains(id));
    let changed = stayed.into_iter().filter(|id| matched.contains(id)).collect();
    (entered, changed)
}

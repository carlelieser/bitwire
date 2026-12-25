//! One open list's state (ADR-0013): its members in order, the selected
//! jobs that no longer match (`outside`, shown before the members), the
//! selection, its version, and the ops not yet sent.

mod keys;
mod outside;
mod refresh;
mod select;
mod told;
mod update;

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

pub(crate) use self::keys::Keys;
use self::outside::Left;
use super::change::{Batch, Emitted, Op, Pending};
use super::key::{Entry, Member, ViewQuery};
use super::order::Order;
use super::selection::{Totals, TotalsNews};
use super::sums::{Kept, Sums};

/// A job as a refresh read it now.
#[derive(Clone, Copy, Debug)]
pub enum Seen<'a> {
    /// It exists and the view's query matches it.
    Matched(&'a JobRecord),
    /// It exists, the query matches it, and the client already holds it
    /// as it is: its row is not sent again.
    Same(&'a JobRecord),
    /// It exists and the query does not match it.
    Unmatched(&'a JobRecord),
    Gone(JobId),
}

/// What [`View::set_window`] found.
#[derive(Debug, PartialEq, Eq)]
pub struct Moved {
    /// The change that was pending, told against the old window.
    pub closed: Option<Emitted>,
    /// Where the window landed: the offset asked for, clamped so the
    /// window ends at the last row.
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
    /// The selected jobs that no longer match, in the order they left.
    outside: Order<Left>,
    /// Each outside row's place, by id.
    left: HashMap<JobId, Left>,
    /// The selected jobs, members or outside, with what their totals take.
    selected: HashMap<JobId, Kept>,
    sums: Sums,
    /// The totals as they were last told.
    told: Totals,
    version: u64,
    pending: Pending,
    seq: u64,
    /// Where the jobs that leave in the pending batch go among the outside
    /// rows, once one has.
    leaving: Option<u64>,
    /// The indexes of the rows the client reads job data for.
    window: Range<usize>,
    /// The window's ids as the pending batch began.
    began: Vec<JobId>,
}

impl View {
    /// The view of `query` over `members`, the jobs it matches, at version
    /// 1, with nothing selected.
    pub fn open(query: ViewQuery, members: &[Member<'_>]) -> Self {
        let keys = Keys::of(query.sort, members, |_| false);
        Self::open_with(query, keys)
    }

    /// [`open`](Self::open) over the keys of the jobs `query` matches.
    pub(crate) fn open_with(query: ViewQuery, keys: Keys) -> Self {
        let mut view = Self {
            query,
            members: Order::default(),
            held: HashMap::new(),
            outside: Order::default(),
            left: HashMap::new(),
            selected: HashMap::new(),
            sums: Sums::default(),
            told: Totals::default(),
            version: 1,
            pending: Pending::default(),
            seq: 0,
            leaving: None,
            window: 0..0,
            began: Vec::new(),
        };
        view.take_in(keys.entries);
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

    /// The work its lists have done since they were last built, in
    /// comparisons and blocks passed.
    pub fn work(&self) -> u64 {
        self.members.work() + self.outside.work()
    }

    /// Up to `count` rows from `offset` on, counting the outside rows
    /// first, then the members.
    pub fn rows(&self, offset: usize, count: usize) -> Vec<JobId> {
        let outside = self.outside.range(offset, count);
        let mut rows: Vec<JobId> = outside.into_iter().map(Left::id).collect();
        let from = offset.saturating_sub(self.outside.len());
        let members = self.members.range(from, count - rows.len());
        rows.extend(members.into_iter().map(Entry::id));
        rows
    }

    /// Takes the change pending against the window it was made in, then
    /// makes the `count` rows from `offset` on the window, the offset
    /// clamped so the window ends at the last row (A-135). The result holds
    /// that change, as [`take`](Self::take) gives it, and what a
    /// `view.window` reply needs: where the window landed, its ids, and
    /// which of them the old window did not show.
    pub fn set_window(&mut self, offset: usize, count: usize) -> Moved {
        let closed = self.take();
        let shown: HashSet<JobId> = self.began.iter().copied().collect();
        let rows = self.outside.len() + self.members.len();
        let landed = offset.min(rows.saturating_sub(count));
        self.window = landed..landed.saturating_add(count);
        self.began = self.window_rows();
        let ids = self.began.clone();
        let entered = ids.iter().copied().filter(|id| !shown.contains(id)).collect();
        Moved {
            closed,
            offset: landed,
            ids,
            entered,
        }
    }

    /// The change gathered since the last one taken, with the version it
    /// leads to and the totals now; `None` when nothing in the list, its
    /// window, or the totals changed. When the totals changed in their
    /// bytes alone ([`TotalsNews::BytesOnly`]), the caller may wait to take;
    /// waiting also holds any row changes pending, which
    /// [`has_rows_pending`](Self::has_rows_pending) tells.
    pub fn take(&mut self) -> Option<Emitted> {
        let now = self.window_rows();
        let began = std::mem::replace(&mut self.began, now.clone());
        self.leaving = None;
        let (ops, read) = match self.pending.take() {
            Batch::Reset => {
                let version = self.bump();
                let selection = self.tell();
                return Some(Emitted::Reset { version, selection });
            }
            Batch::Ops { ops, read } => (ops, read),
        };
        let (entered, changed) = told(&began, now, &read);
        let news = self.totals_news();
        let is_quiet = ops.is_empty() && entered.is_empty() && changed.is_empty();
        if is_quiet && news == TotalsNews::None {
            return None;
        }
        let base = self.version;
        Some(Emitted::Changed {
            base,
            version: self.bump(),
            ops,
            entered,
            changed,
            selection: self.tell(),
            news,
        })
    }

    /// Whether [`take`](Self::take) would carry row changes now: a reset,
    /// ops, or rows of the window entered or read; false when only the
    /// totals changed.
    pub fn has_rows_pending(&self) -> bool {
        let Some((ops, read)) = self.pending.peek() else {
            return true;
        };
        if !ops.is_empty() {
            return true;
        }
        let (entered, changed) = told(&self.began, self.window_rows(), read);
        !entered.is_empty() || !changed.is_empty()
    }

    /// Makes the next change a reset, whatever is pending.
    pub fn reset(&mut self) {
        self.pending.reset();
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

    /// Takes the member out; returns the index it had among the rows.
    fn take_out(&mut self, id: JobId) -> Option<usize> {
        let entry = self.held.remove(&id)?;
        let sort = self.query.sort;
        let at = self
            .members
            .remove(&entry, |left, right| sort.compare(left, right));
        Some(self.outside.len() + at.expect("a held member is in the list"))
    }

    /// Puts a member in at `entry`; returns its index among the rows.
    fn put_member(&mut self, entry: Entry) -> usize {
        let sort = self.query.sort;
        self.held.insert(entry.id(), entry.clone());
        let at = self
            .members
            .insert(entry, |left, right| sort.compare(left, right));
        self.outside.len() + at
    }

    /// Adds `op` to the change not yet taken.
    fn push(&mut self, op: Op) {
        self.pending.push(op);
    }
}

/// The rows of the window `now` that were not in it as the batch `began`,
/// and those in it then and now that the batch read; each in window order.
fn told(began: &[JobId], now: Vec<JobId>, read: &HashSet<JobId>) -> (Vec<JobId>, Vec<JobId>) {
    let was_in: HashSet<&JobId> = began.iter().collect();
    let (stayed, entered): (Vec<JobId>, Vec<JobId>) = now.into_iter().partition(|id| was_in.contains(id));
    let changed = stayed.into_iter().filter(|id| read.contains(id)).collect();
    (entered, changed)
}

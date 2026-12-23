//! One open list's state (ADR-0013): its members in order, the selected
//! jobs that no longer match (`outside`, shown before the members), the
//! selection, its version, and the ops not yet sent.

mod refresh;
mod select;
mod update;

use std::collections::{HashMap, HashSet};

use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::change::{Batch, Emitted, Op, Pending};
use super::key::{Entry, Member, ViewQuery};
use super::order::Order;
use super::selection::{Facts, Sums, Totals};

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
    /// By the order the jobs stopped matching in.
    outside: Order<(u64, JobId)>,
    held: HashMap<JobId, Held>,
    selected: HashSet<JobId>,
    sums: Sums,
    version: u64,
    pending: Pending,
    seq: u64,
    sent: Totals,
}

/// A row the view holds.
#[derive(Clone, Debug)]
struct Held {
    place: Place,
    facts: Facts,
}

#[derive(Clone, Debug)]
enum Place {
    Member(Entry),
    Outside(u64),
}

impl View {
    /// The view of `query` over `members`, the jobs it matches, at version 1.
    pub fn open(query: ViewQuery, members: &[Member<'_>]) -> Self {
        let sums = Sums::default();
        let mut view = Self {
            query,
            members: Order::default(),
            outside: Order::default(),
            held: HashMap::new(),
            selected: HashSet::new(),
            sent: sums.totals(0),
            sums,
            version: 1,
            pending: Pending::default(),
            seq: 0,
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

    pub fn outside_count(&self) -> usize {
        self.outside.len()
    }

    pub fn is_selected(&self, id: JobId) -> bool {
        self.selected.contains(&id)
    }

    pub fn totals(&self) -> Totals {
        self.sums.totals(self.outside_len())
    }

    /// The work its lists have done since they were last built, in
    /// comparisons and blocks passed.
    pub fn work(&self) -> u64 {
        self.members.work() + self.outside.work()
    }

    /// Up to `count` rows from `offset` on: outside rows, then members.
    pub fn rows(&self, offset: usize, count: usize) -> Vec<JobId> {
        let outside = self.outside.range(offset, count);
        let mut rows: Vec<JobId> = outside.into_iter().map(|(_, id)| *id).collect();
        let member_offset = offset.saturating_sub(self.outside.len());
        let members = self.members.range(member_offset, count - rows.len());
        rows.extend(members.into_iter().map(Entry::id));
        rows
    }

    /// The change gathered since the last one taken, with the version it
    /// leads to; `None` when nothing changed.
    pub fn take(&mut self) -> Option<Emitted> {
        let totals = self.totals();
        let selection = (totals != self.sent).then(|| totals.clone());
        let batch = self.pending.take();
        if let Batch::Ops(ops) = &batch
            && ops.is_empty()
            && selection.is_none()
        {
            return None;
        }
        self.sent = totals;
        let base = self.version;
        self.version += 1;
        let version = self.version;
        Some(match batch {
            Batch::Reset => Emitted::Reset { version, selection },
            Batch::Ops(ops) => Emitted::Changed {
                base,
                version,
                ops,
                selection,
            },
        })
    }

    fn outside_len(&self) -> u64 {
        u64::try_from(self.outside.len()).expect("rows fit u64")
    }

    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// The row's index among the rows shown.
    fn index(&self, id: JobId) -> Option<usize> {
        match &self.held.get(&id)?.place {
            Place::Member(entry) => {
                let sort = self.query.sort;
                let at = self.members.index_of(entry, |left, right| sort.compare(left, right))?;
                Some(self.outside.len() + at)
            }
            Place::Outside(seq) => self.outside.index_of(&(*seq, id), Ord::cmp),
        }
    }

    /// Takes the row out of its list, not out of `held`; returns the index
    /// it had among the rows shown.
    fn take_out(&mut self, id: JobId) -> Option<usize> {
        match self.held.get(&id)?.place.clone() {
            Place::Member(entry) => {
                let sort = self.query.sort;
                let at = self.members.remove(&entry, |left, right| sort.compare(left, right))?;
                Some(self.outside.len() + at)
            }
            Place::Outside(seq) => self.outside.remove(&(seq, id), Ord::cmp),
        }
    }

    /// Puts a held job among the members at `entry`; returns its index
    /// among the rows shown.
    fn put_member(&mut self, entry: Entry) -> usize {
        let sort = self.query.sort;
        let id = entry.id();
        let at = self.members.insert(entry.clone(), |left, right| sort.compare(left, right));
        self.held.get_mut(&id).expect("a held job").place = Place::Member(entry);
        self.outside.len() + at
    }

    /// Puts a held job last among the outside rows; returns its index.
    fn put_outside(&mut self, id: JobId) -> usize {
        let seq = self.next_seq();
        self.held.get_mut(&id).expect("a held job").place = Place::Outside(seq);
        self.outside.insert((seq, id), Ord::cmp)
    }

    /// Adds `op` to the change not yet taken.
    fn push(&mut self, op: Op) {
        self.pending.push(op);
    }
}

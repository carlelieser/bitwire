//! "Refresh job X": put X at its current key, among the outside rows, or
//! take it out, from the job as read now. Applying the same read twice
//! changes nothing.

use bw_core::ids::JobId;
use bw_core::ports::{JobCursor, JobRecord};

use super::{Seen, View};
use crate::views::change::Op;
use crate::views::key::{Entry, ViewSort};
use crate::views::selection::Facts;

impl View {
    pub fn refresh(&mut self, seen: Seen<'_>) {
        match seen {
            Seen::Matched(job) => {
                self.pending.read(job.id);
                self.matched(job);
            }
            Seen::Same(job) => self.matched(job),
            Seen::Unmatched(job) => self.unmatched(job),
            Seen::Gone(id) => self.forget(id),
        }
    }

    /// A member under a live sort keeps its key; under a stored sort it
    /// moves to its key now. An outside row rejoins the members.
    fn matched(&mut self, job: &JobRecord) {
        self.note_facts(job.id, Facts::of(job));
        if self.left.contains_key(&job.id) {
            return self.rejoin(job);
        }
        let Some(old) = self.held.get(&job.id) else {
            return self.join(job);
        };
        let ViewSort::Stored(order) = self.query.sort else {
            return;
        };
        let entry = Entry::Stored(JobCursor::after(job, order));
        if entry == *old {
            return;
        }
        let from = self.take_out(job.id).expect("a member");
        let to = self.put_member(entry);
        self.push_move(from, to);
    }

    /// A selected member that stops matching goes among the outside rows;
    /// an outside row stays; any other job leaves the view.
    fn unmatched(&mut self, job: &JobRecord) {
        if !self.is_selected(job.id) {
            return self.forget(job.id);
        }
        self.pending.read(job.id);
        self.note_facts(job.id, Facts::of(job));
        let Some(entry) = self.held.get(&job.id).cloned() else {
            return;
        };
        let from = self.take_out(job.id).expect("a member");
        let to = self.put_outside(entry);
        self.push_move(from, to);
    }

    /// A job that was not in the view comes to match.
    fn join(&mut self, job: &JobRecord) {
        let entry = self.arriving(job);
        let at = self.put_member(entry);
        self.push(Op::Insert { at, id: job.id });
    }

    /// An outside row's job matches again.
    fn rejoin(&mut self, job: &JobRecord) {
        let from = self.take_outside(job.id).expect("an outside row");
        let entry = self.arriving(job);
        let to = self.put_member(entry);
        self.push_move(from, to);
    }

    /// Where a job that comes to match sorts: at its key, or under a live
    /// sort before every frozen key.
    fn arriving(&mut self, job: &JobRecord) -> Entry {
        match self.query.sort {
            ViewSort::Stored(order) => Entry::Stored(JobCursor::after(job, order)),
            ViewSort::Live(_) => Entry::Arrived {
                seq: self.next_seq(),
                id: job.id,
            },
        }
    }

    /// Takes the job out of the view and out of the selection.
    pub(super) fn forget(&mut self, id: JobId) {
        let at = match self.take_outside(id) {
            Some(at) => Some(at),
            None => self.take_out(id),
        };
        if let Some(at) = at {
            self.push(Op::Remove { at });
        }
        if let Some(facts) = self.selected.remove(&id) {
            self.sums.take(facts);
        }
    }

    /// A selected job's totals take `facts` in place of its old ones.
    pub(super) fn note_facts(&mut self, id: JobId, facts: Facts) {
        let Some(old) = self.selected.get(&id).copied() else {
            return;
        };
        self.sums.take(old);
        let kept = self.sums.add(facts);
        self.selected.insert(id, kept);
    }

    fn push_move(&mut self, from: usize, to: usize) {
        if from != to {
            self.push(Op::Move { from, to });
        }
    }
}

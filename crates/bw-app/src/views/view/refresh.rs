//! "Refresh job X": put X at its current key, take it out, or leave it,
//! from the job as read now. Applying the same read twice changes nothing.

use bw_core::ids::JobId;
use bw_core::ports::{JobCursor, JobRecord};

use super::{Seen, View};
use crate::views::change::Op;
use crate::views::key::{Entry, ViewSort};

impl View {
    pub fn refresh(&mut self, seen: Seen<'_>) {
        match seen {
            Seen::Matched(job) => self.matched(job),
            Seen::Unmatched(job) => self.forget(job.id),
            Seen::Gone(id) => self.forget(id),
        }
    }

    /// A member under a live sort keeps its key; under a stored sort it
    /// moves to its key now.
    fn matched(&mut self, job: &JobRecord) {
        let Some(old) = self.held.get(&job.id) else {
            return self.join(job);
        };
        let ViewSort::Stored(order) = self.query.sort else {
            return self.pending.changed_in_place(job.id);
        };
        let entry = Entry::Stored(JobCursor::after(job, order));
        if entry == *old {
            return self.pending.changed_in_place(job.id);
        }
        let from = self.take_out(job.id).expect("a member");
        let to = self.put_member(entry);
        if from == to {
            return self.pending.changed_in_place(job.id);
        }
        self.pending.left_place(job.id);
        self.push(Op::Move { from, to });
    }

    /// A job that was not in the view comes to match: at its key, or under
    /// a live sort before every frozen key.
    fn join(&mut self, job: &JobRecord) {
        let entry = match self.query.sort {
            ViewSort::Stored(order) => Entry::Stored(JobCursor::after(job, order)),
            ViewSort::Live(_) => Entry::Arrived {
                seq: self.next_seq(),
                id: job.id,
            },
        };
        let at = self.put_member(entry);
        self.push(Op::Insert { at, id: job.id });
    }

    fn forget(&mut self, id: JobId) {
        if let Some(at) = self.take_out(id) {
            self.pending.left_place(id);
            self.push(Op::Remove { at });
        }
    }
}

//! "Refresh job X": put X at its current key, take it out, or leave it,
//! from the job as read now. Applying the same read twice changes nothing.

use bw_core::ids::JobId;
use bw_core::ports::{JobCursor, JobRecord};

use super::{Held, Place, Seen, View};
use crate::views::change::Op;
use crate::views::key::{Entry, ViewSort};
use crate::views::selection::Facts;

impl View {
    pub fn refresh(&mut self, seen: Seen<'_>) {
        match seen {
            Seen::Matched(job) => self.matched(job),
            Seen::Unmatched(job) => self.unmatched(job),
            Seen::Gone(id) => self.forget(id),
        }
    }

    fn matched(&mut self, job: &JobRecord) {
        let Some(held) = self.held.get(&job.id) else {
            return self.join(job);
        };
        let place = held.place.clone();
        self.set_facts(job);
        let entry = match (place, self.query.sort) {
            (Place::Member(_), ViewSort::Live(_)) => return,
            (Place::Member(old), ViewSort::Stored(order)) => {
                let entry = Entry::Stored(JobCursor::after(job, order));
                if entry == old {
                    return;
                }
                entry
            }
            (Place::Outside(_), _) => self.entry_of_newcomer(job),
        };
        let from = self.take_out(job.id).expect("a held row");
        let to = self.put_member(entry);
        if from != to {
            self.push(Op::Move { from, to });
        }
    }

    /// A job that was not in the view comes to match.
    fn join(&mut self, job: &JobRecord) {
        let entry = self.entry_of_newcomer(job);
        let held = Held {
            place: Place::Member(entry.clone()),
            facts: Facts::of(job),
        };
        self.held.insert(job.id, held);
        let at = self.put_member(entry);
        self.push(Op::Insert { at, id: job.id });
    }

    /// A selected member that stops matching goes last among the outside
    /// rows; an unselected one leaves the view.
    fn unmatched(&mut self, job: &JobRecord) {
        let Some(held) = self.held.get(&job.id) else {
            return;
        };
        if matches!(held.place, Place::Outside(_)) {
            return self.set_facts(job);
        }
        if !self.is_selected(job.id) {
            return self.forget(job.id);
        }
        self.set_facts(job);
        let from = self.take_out(job.id).expect("a held row");
        let to = self.put_outside(job.id);
        self.push(Op::Move { from, to });
    }

    /// Takes the job out of the view and out of the selection.
    pub(super) fn forget(&mut self, id: JobId) {
        let Some(at) = self.take_out(id) else {
            return;
        };
        self.push(Op::Remove { at });
        let held = self.held.remove(&id).expect("a held row");
        if self.selected.remove(&id) {
            self.sums.take(held.facts);
        }
    }

    /// Where a job that comes to match sorts: at its key, or under a live
    /// sort before every frozen key.
    fn entry_of_newcomer(&mut self, job: &JobRecord) -> Entry {
        match self.query.sort {
            ViewSort::Stored(order) => Entry::Stored(JobCursor::after(job, order)),
            ViewSort::Live(_) => Entry::Late {
                seq: self.next_seq(),
                id: job.id,
            },
        }
    }

    fn set_facts(&mut self, job: &JobRecord) {
        let facts = Facts::of(job);
        let held = self.held.get_mut(&job.id).expect("a held row");
        let old = std::mem::replace(&mut held.facts, facts);
        if self.selected.contains(&job.id) {
            self.sums.take(old);
            self.sums.add(facts);
        }
    }
}

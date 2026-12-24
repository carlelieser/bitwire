//! Each job a removal took off the list, as the store's transaction shows
//! it, and what became of its data, as the disk's record shows it.

use std::path::PathBuf;

use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::{JobRecord, StorageErrorKind};
use bw_testkit::fakes::StorageOp;

use super::spec::{self, Work};

/// What became of a removed job's data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Its work has not run yet.
    Pending,
    /// The data is where the choice puts it; Undo can bring the job back.
    /// `is_trashed`: its file is in the Trash.
    Restorable { is_trashed: bool },
    /// The disk refused, so the data stays; Undo can bring the job back.
    Refused(StorageErrorKind),
    /// Its part is gone, or it never had one: the removal is final.
    Final,
    /// Its process ended, or a stop's bound passed, before its work ended:
    /// what is on disk is not known.
    Cut,
}

impl Outcome {
    pub fn is_restorable(&self) -> bool {
        matches!(self, Self::Restorable { .. } | Self::Refused(_))
    }
}

#[derive(Clone, Debug)]
pub struct Taken {
    /// As the store had it just before the transaction.
    pub record: JobRecord,
    /// The name of its part, when it had a resource.
    pub part: Option<String>,
    /// The removal calls that may have taken it, each with the work its
    /// choice gives the job's data: each names it, admits its state, and has
    /// it in a batch with every job the transaction took. One once known.
    pub options: Vec<(usize, Work)>,
    pub outcome: Outcome,
    /// For a part's deletion: the part was opened to be deleted.
    pub is_prepared: bool,
    /// A call for its work waits at a gate.
    pub is_in_flight: bool,
    pub undo: Option<RemovalId>,
    /// A restore put it back.
    pub is_back: bool,
    /// As the restore's transaction stored it.
    pub returned: Option<JobRecord>,
    /// The restore calls that may have brought it back.
    pub back_by: Vec<usize>,
    /// Its process ended, and its Undo with it.
    pub is_ended: bool,
    /// The reply of the call that took it came.
    pub is_reported: bool,
    /// The reply of the restore that brought it back came.
    pub is_claimed: bool,
    /// Its file was left in the Trash by the restore that brought it back
    /// before this removal.
    pub is_file_away: bool,
    /// How its untrash went, when a restore tried it.
    pub untrash: Option<Result<(), StorageErrorKind>>,
    /// Operations on its part that its own transfer, still running, can
    /// have made as well as one of the calls: learned once one call is left.
    pub unsure: Vec<StorageOp>,
    /// When the transaction took it.
    pub at: std::time::Duration,
    /// Each call that may have taken it opened a removal of its own.
    pub is_own_removal: bool,
    /// The jobs its transaction took with it.
    pub batch: Vec<JobId>,
    /// Its batch began its data's work, so its transfer has let go.
    pub is_halted: bool,
}

impl Taken {
    pub fn id(&self) -> JobId {
        self.record.id
    }

    /// Where its file is, or its part's target.
    pub fn file(&self) -> PathBuf {
        spec::path_in(&self.record, &self.record.name)
    }

    pub fn part_path(&self) -> Option<PathBuf> {
        self.part.as_deref().map(|part| spec::path_in(&self.record, part))
    }

    /// The call that took it, once only one can have.
    pub fn call(&self) -> Option<usize> {
        match self.options.as_slice() {
            [(call, _)] => Some(*call),
            _ => None,
        }
    }

    /// What its data needs, once every call that can have taken it agrees.
    pub fn work(&self) -> Option<&Work> {
        let (_, first) = self.options.first()?;
        let is_agreed = self.options.iter().all(|(_, work)| work == first);
        is_agreed.then_some(first)
    }

    /// Keeps only the calls `keep` admits; work with nothing to do ends at
    /// once when they agree on it.
    pub fn narrow(&mut self, keep: impl Fn(usize, &Work) -> bool) {
        self.options.retain(|(call, work)| keep(*call, work));
        if self.work().is_some() {
            // The ops put aside came before any call held now, which stays
            // in flight.
            let is_in_flight = self.is_in_flight;
            for op in std::mem::take(&mut self.unsure) {
                self.learn(&op);
            }
            self.is_in_flight |= is_in_flight;
        }
        let settled = match self.work() {
            _ if self.outcome != Outcome::Pending => return,
            Some(Work::Nothing) => Outcome::Restorable { is_trashed: false },
            Some(Work::Final) => Outcome::Final,
            _ => return,
        };
        self.outcome = settled;
    }

    /// Learns from `op` when it is this job's work, for any call that can
    /// have taken it; whether it was.
    pub fn learn(&mut self, op: &StorageOp) -> bool {
        // The job's own transfer can touch its part till its halt ends, and
        // the removal's own work comes after: the last word on a part wins.
        let is_revisable = !self.is_reported && matches!(self.work(), Some(Work::DeletePart(_)));
        let is_for = |work: &Work| is_op_of(work, op);
        let is_its = self.options.iter().any(|(_, work)| is_for(work));
        // A call a stop's bound cut off still lands, as the disk carries it out.
        if self.outcome == Outcome::Cut {
            return is_its && self.is_in_flight;
        }
        if (self.outcome != Outcome::Pending && !is_revisable) || !is_its {
            return false;
        }
        if self.work().is_none() && spec::holds_slot(self.record.state) {
            self.unsure.push(op.clone());
            return true;
        }
        self.narrow(|_, work| is_for(work));
        self.is_in_flight = false;
        let settled = match op.operation {
            "trash" => Some(trashed(op)),
            _ => deleted(op),
        };
        self.is_prepared |= op.operation == "prepare";
        match settled {
            Some(outcome) => self.outcome = outcome,
            // A part made again after its deletion is there once more.
            None if is_revisable && op.outcome.is_ok() => self.outcome = Outcome::Pending,
            None => {}
        }
        true
    }

    /// Whether a call held at a gate on `file` is its work.
    pub fn is_work_on(&self, file: &std::path::Path) -> bool {
        let is_pending = self.outcome == Outcome::Pending;
        let is_on = self.options.iter().any(|(_, work)| match work {
            Work::Trash(path) | Work::DeletePart(path) => path == file,
            _ => false,
        });
        is_pending && is_on
    }
}

fn is_op_of(work: &Work, op: &StorageOp) -> bool {
    match (work, op.operation) {
        (Work::Trash(path), "trash") => *path == op.path,
        (Work::DeletePart(path), "prepare" | "discard") => *path == op.path,
        _ => false,
    }
}

fn trashed(op: &StorageOp) -> Outcome {
    match op.outcome {
        Ok(()) => Outcome::Restorable { is_trashed: true },
        // A file someone already moved needs nothing more.
        Err(StorageErrorKind::NotFound) => Outcome::Restorable { is_trashed: false },
        Err(kind) => Outcome::Refused(kind),
    }
}

/// What an operation of a part's deletion settles: a prepare that worked
/// settles nothing yet.
fn deleted(op: &StorageOp) -> Option<Outcome> {
    match op.outcome {
        Ok(()) if op.operation == "prepare" => None,
        Ok(()) | Err(StorageErrorKind::NotFound) => Some(Outcome::Final),
        Err(kind) => Some(Outcome::Refused(kind)),
    }
}

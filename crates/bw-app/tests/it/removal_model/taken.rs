use std::path::PathBuf;

use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::{JobRecord, StorageErrorKind};
use bw_testkit::fakes::StorageOp;

use super::spec::{self, Work};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    Restorable {
        is_trashed: bool,
    },
    Refused(StorageErrorKind),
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
    pub record: JobRecord,
    pub part: Option<String>,
    pub options: Vec<(usize, Work)>,
    pub outcome: Outcome,
    pub is_prepared: bool,
    pub is_in_flight: bool,
    pub undo: Option<RemovalId>,
    pub is_back: bool,
    pub returned: Option<JobRecord>,
    pub back_by: Vec<usize>,
    pub is_ended: bool,
    pub is_reported: bool,
    pub is_claimed: bool,
    pub is_file_away: bool,
    pub untrash: Option<Result<(), StorageErrorKind>>,
    /// Operations on its part that its own transfer, still running, can
    /// have made as well as one of the calls: learned once one call is left.
    pub unsure: Vec<StorageOp>,
    pub at: std::time::Duration,
    pub is_own_removal: bool,
    pub batch: Vec<JobId>,
    pub is_halted: bool,
}

impl Taken {
    pub fn id(&self) -> JobId {
        self.record.id
    }

    pub fn file(&self) -> PathBuf {
        spec::path_in(&self.record, &self.record.source.name)
    }

    pub fn part_path(&self) -> Option<PathBuf> {
        self.part.as_deref().map(|part| spec::path_in(&self.record, part))
    }

    pub fn call(&self) -> Option<usize> {
        match self.options.as_slice() {
            [(call, _)] => Some(*call),
            _ => None,
        }
    }

    pub fn work(&self) -> Option<&Work> {
        let (_, first) = self.options.first()?;
        let is_agreed = self.options.iter().all(|(_, work)| work == first);
        is_agreed.then_some(first)
    }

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
        if self.work().is_none() && spec::holds_slot(self.record.status.state) {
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

fn deleted(op: &StorageOp) -> Option<Outcome> {
    match op.outcome {
        Ok(()) if op.operation == "prepare" => None,
        Ok(()) | Err(StorageErrorKind::NotFound) => Some(Outcome::Final),
        Err(kind) => Some(Outcome::Refused(kind)),
    }
}

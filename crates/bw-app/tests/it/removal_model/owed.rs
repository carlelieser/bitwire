//! The file work removals owe, as the store's transactions write it: each
//! job taken with real work owes it from the transaction that took it,
//! and a start works through what a process left owed before any job
//! runs, but for a name a listed job has, and keeps only what the disk
//! refused.

use std::path::Path;

use bw_core::ids::JobId;
use bw_core::ports::{FileWork, StateWrite};
use bw_testkit::fakes::StorageOp;

use super::det::{HashMap, HashSet};
use super::oracle::Oracle;
use super::spec::{self, Work};
use super::taken::{Outcome, Taken};

#[derive(Default)]
pub struct Owed {
    /// The rows, as the transactions the store took left them.
    rows: HashMap<JobId, FileWork>,
    /// The rows as the last process ended.
    at_end: HashMap<JobId, FileWork>,
    /// Rows the start running worked on.
    worked: HashSet<JobId>,
    /// Rows whose work the disk refused at the start running.
    refused: HashSet<JobId>,
    /// A process began and its start has not returned.
    pub is_starting: bool,
}

impl Owed {
    /// Takes the rows `writes` change; whether they clear one a job owed
    /// that they do not remove, as a removal's commit clears what the
    /// store would not clear before.
    pub fn apply(&mut self, writes: &[StateWrite]) -> bool {
        let deleted: HashSet<JobId> = writes
            .iter()
            .filter_map(|write| match write {
                StateWrite::DeleteJob(id) => Some(*id),
                _ => None,
            })
            .collect();
        let is_late = writes.iter().any(|write| {
            matches!(write, StateWrite::DeleteRemovalWork(id) if !deleted.is_empty() && !deleted.contains(id))
        });
        for write in writes {
            match write {
                StateWrite::PutRemovalWork(row) => {
                    self.rows.insert(row.job, row.work.clone());
                }
                StateWrite::DeleteRemovalWork(job) => {
                    self.rows.remove(job);
                }
                _ => {}
            }
        }
        is_late
    }

    pub fn ended(&mut self) {
        self.at_end = self.rows.clone();
        self.worked.clear();
        self.refused.clear();
    }
}

/// A job on the list owes no file work: a restore clears what its job
/// owed in the transaction that brings it back.
pub fn check_listed(oracle: &Oracle) -> Result<(), String> {
    let listed = oracle.owed.rows.iter().find(|(job, _)| oracle.rows.has(**job));
    match listed {
        Some((job, work)) => Err(format!("{job} is on the list and still owes {work:?}")),
        None => Ok(()),
    }
}

/// A job a transaction took with work its calls agree on owes it, in that
/// transaction, on that path.
pub fn check_took(oracle: &Oracle, one: &Taken) -> Result<(), String> {
    let row = oracle.owed.rows.get(&one.id());
    let is_owed = match (one.work(), row) {
        (Some(Work::Trash(path)), Some(FileWork::Trash(owed))) => path == owed,
        (Some(Work::DeletePart(path)), Some(FileWork::Discard(owed))) => path == owed,
        (Some(Work::Trash(_) | Work::DeletePart(_)), _) => false,
        (Some(Work::Nothing | Work::Final), owed) => owed.is_none(),
        (None, _) => true,
    };
    match is_owed {
        true => Ok(()),
        false => Err(format!(
            "{} left the list, and the store owes {row:?} for its data",
            one.id()
        )),
    }
}

/// A call on the disk while a process starts is the start's: work a row
/// owes, on a name no listed job has; whether it was.
pub fn at_start(oracle: &mut Oracle, op: &StorageOp) -> Result<bool, String> {
    if !oracle.owed.is_starting {
        return Ok(false);
    }
    let path = op.path.clone();
    let row = oracle.owed.at_end.iter().find(|(_, work)| is_op_on(work, op));
    let Some((job, _)) = row.map(|(job, work)| (*job, work.clone())) else {
        return Ok(false);
    };
    if is_listed_name(oracle, &path) {
        return Err(format!(
            "a start worked on {}, a listed job's name",
            path.display()
        ));
    }
    if let Some(later) = removed_since(oracle, job, &path) {
        return Err(format!(
            "a start worked on {} for {job}, and {later}, removed since, has that name",
            path.display()
        ));
    }
    oracle.owed.worked.insert(job);
    if is_refused(op) {
        oracle.owed.refused.insert(job);
    }
    oracle.coverage.count("owed at start");
    if let Some(one) = oracle.taken.iter_mut().rev().find(|one| one.id() == job) {
        one.outcome = settled(op, &one.outcome);
    }
    Ok(true)
}

/// Once a start ran, it owes only the work the disk refused, and it
/// worked every row the last process left but those on a name a listed
/// job has.
pub fn check_started(oracle: &mut Oracle) -> Result<(), String> {
    oracle.owed.is_starting = false;
    let owed = &oracle.owed;
    if let Some(job) = owed.rows.keys().find(|job| !owed.refused.contains(*job)) {
        return Err(format!("the start left {job}'s file work owed"));
    }
    if let Some(job) = owed.refused.iter().find(|job| !owed.rows.contains_key(*job)) {
        return Err(format!(
            "the start dropped {job}'s file work, which the disk refused"
        ));
    }
    let unworked = oracle
        .owed
        .at_end
        .iter()
        .filter(|(job, _)| !oracle.owed.worked.contains(*job));
    let unworked: Vec<(JobId, FileWork)> = unworked.map(|(job, work)| (*job, work.clone())).collect();
    for (job, work) in unworked {
        if !is_listed_name(oracle, work_path(&work)) && !oracle.rows.has(job) {
            return Err(format!("the start never worked {job}'s {work:?}"));
        }
        oracle.coverage.count("owed on a listed name");
    }
    Ok(())
}

fn is_refused(op: &StorageOp) -> bool {
    op.outcome
        .is_err_and(|kind| kind != bw_core::ports::StorageErrorKind::NotFound)
}

fn settled(op: &StorageOp, before: &Outcome) -> Outcome {
    match (op.operation, op.outcome) {
        ("trash", Ok(())) => Outcome::Restorable { is_trashed: true },
        ("trash", Err(bw_core::ports::StorageErrorKind::NotFound)) => {
            Outcome::Restorable { is_trashed: false }
        }
        ("trash", Err(kind)) => Outcome::Refused(kind),
        ("prepare", Ok(())) => before.clone(),
        (_, Ok(()) | Err(bw_core::ports::StorageErrorKind::NotFound)) => Outcome::Final,
        (_, Err(kind)) => Outcome::Refused(kind),
    }
}

fn work_path(work: &FileWork) -> &Path {
    work.path()
}

fn is_op_on(work: &FileWork, op: &StorageOp) -> bool {
    match work {
        FileWork::Trash(path) => op.operation == "trash" && *path == op.path,
        FileWork::Discard(path) => matches!(op.operation, "prepare" | "discard") && *path == op.path,
        // The model removes no torrent.
        FileWork::Torrent { .. } => false,
    }
}

/// Whether a listed job's file or part has the name of `path`, or of its
/// part, as the volume compares names.
fn is_listed_name(oracle: &Oracle, path: &Path) -> bool {
    let key = oracle.fold(path);
    let part = oracle.fold(&part_of(path));
    oracle.rows.jobs.values().any(|job| {
        let resource = oracle.rows.part(job.id).unwrap_or(&job.name);
        let files = [spec::path_in(job, &job.name), spec::path_in(job, resource)];
        let names = files
            .iter()
            .flat_map(|file| [oracle.fold(file), oracle.fold(&part_of(file))]);
        names.into_iter().any(|name| name == key || name == part)
    })
}

fn part_of(path: &Path) -> std::path::PathBuf {
    let target = bw_core::path::TargetPath::new(path.to_path_buf());
    target.map_or_else(|_| path.to_path_buf(), |target| target.part_path())
}

/// A job removed after `job` on the name of `path`, whose commit cleared
/// what `job` owed there.
fn removed_since(oracle: &Oracle, job: JobId, path: &Path) -> Option<JobId> {
    let at = oracle.taken.iter().rposition(|one| one.id() == job)?;
    let key = oracle.fold(path);
    let is_on = |one: &&Taken| {
        let names = [Some(one.file()), one.part_path()];
        names.iter().flatten().any(|name| oracle.fold(name) == key)
    };
    let later = oracle.taken[at + 1..].iter().filter(|one| one.id() != job);
    later.filter(is_on).map(Taken::id).next()
}

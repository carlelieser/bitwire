//! What the disk's record tells the model: what became of each removed
//! job's data, which file a restore brought back, and that nothing moves,
//! or writes, that no work explains.

use std::path::Path;

use bw_core::job::State;
use bw_testkit::fakes::StorageOp;

use super::oracle::Oracle;
use super::spec;
use super::taken::{Outcome, Taken};

pub fn op(oracle: &mut Oracle, op: &StorageOp) -> Result<(), String> {
    let key = oracle.fold(&op.path);
    let is_case_insensitive = oracle.is_case_insensitive;
    for adding in oracle.adding.values_mut() {
        adding.is_disturbed |= spec::fold(&adding.wanted, is_case_insensitive) == key;
    }
    match op.operation {
        "trash" | "prepare" | "discard" => work(oracle, op),
        "restore" => untrash(oracle, op),
        "write_at" => written(oracle, op),
        "finalize" => {
            oracle.coverage.storage(op);
            placed(oracle, op);
            Ok(())
        }
        _ => {
            oracle.coverage.storage(op);
            Ok(())
        }
    }
}

/// A listed job's part became its file. Two faults of main, outside
/// removals, are noted to be excused: a pause that lands while the file is
/// placed leaves the job paused and its file on disk, and a file numbered
/// at the finalize can take a name another job has. Only an unfinished job
/// places a file: a finished one back from Undo keeps its resource's name,
/// which may be the part's.
fn placed(oracle: &mut Oracle, op: &StorageOp) {
    let (Ok(()), Some(to)) = (op.outcome, &op.to) else {
        return;
    };
    let owner = oracle.rows.jobs.values().find(|job| {
        let part = oracle.rows.part(job.id).map(|part| spec::path_in(job, part));
        job.state != State::Complete && part.as_deref() == Some(op.path.as_path())
    });
    let Some(owner) = owner.map(|job| job.id) else {
        return;
    };
    oracle.placed_by.insert(to.clone(), owner);
    if *to != op.path {
        oracle.numbered.insert(owner);
    }
}

/// The removal work `op` is, if any: a move to the Trash must be one.
fn work(oracle: &mut Oracle, op: &StorageOp) -> Result<(), String> {
    if super::owed::at_start(oracle, op)? {
        oracle.coverage.storage(op);
        return Ok(());
    }
    if op.operation == "trash" {
        not_back_yet(oracle, op)?;
    }
    // A part a listed job holds is its transfer's, not a removal's.
    if op.operation != "trash" && is_listed_part(oracle, &op.path) {
        return Ok(());
    }
    // The latest removal that took the path is the one whose work it is:
    // an older one on the same name settled before the name was let go.
    let learned = oracle.taken.iter_mut().enumerate().rev();
    let mut learned = learned.filter(|(_, one)| !one.is_ended);
    let learned = learned.find_map(|(index, one)| one.learn(op).then_some(index));
    if let Some(index) = learned {
        oracle.coverage.storage(op);
        halted(oracle, index, op.operation);
        return Ok(());
    }
    match op.operation {
        "trash" => Err(format!(
            "{} went to the Trash, and no removal's choice sends it there",
            op.path.display()
        )),
        _ => Ok(()),
    }
}

/// A batch deals with its jobs' data once it halted each of their
/// transfers, so its first call for it says they all let go. A transfer
/// opens and empties its part only as it starts, so a call on the part of
/// a job taken while starting can be its own.
fn halted(oracle: &mut Oracle, index: usize, operation: &str) {
    let one = &oracle.taken[index];
    if operation != "trash" && one.record.state == bw_core::job::State::Starting {
        return;
    }
    let batch = one.batch.clone();
    let live = oracle.taken.iter_mut().filter(|other| !other.is_ended);
    live.filter(|other| other.batch == batch)
        .for_each(|other| other.is_halted = true);
}

/// A restore waits for the batch still moving its jobs' files, so none
/// goes to the Trash once its job is back on the list.
fn not_back_yet(oracle: &Oracle, op: &StorageOp) -> Result<(), String> {
    let last = oracle.taken.iter().rev().find(|one| one.file() == op.path);
    let back = last.filter(|one| one.is_back && !one.is_ended && oracle.rows.has(one.id()));
    match back {
        Some(one) => Err(format!(
            "{} went to the Trash after a restore brought {} back",
            op.path.display(),
            one.id()
        )),
        None => Ok(()),
    }
}

/// A file a restore asked back from the Trash.
fn untrash(oracle: &mut Oracle, op: &StorageOp) -> Result<(), String> {
    let is_asked = |one: &&mut Taken| {
        let is_trashed = one.outcome == Outcome::Restorable { is_trashed: true };
        is_trashed && !one.is_back && !one.is_ended && one.file() == op.path
    };
    let Some(one) = oracle.taken.iter_mut().find(is_asked) else {
        return Err(format!(
            "{} came back from the Trash, and no job held there has that name",
            op.path.display()
        ));
    };
    one.untrash = Some(op.outcome);
    if op.outcome.is_ok() {
        one.outcome = Outcome::Restorable { is_trashed: false };
    }
    oracle.coverage.untrashed(op.outcome.is_ok());
    Ok(())
}

fn is_listed_part(oracle: &Oracle, path: &Path) -> bool {
    oracle.rows.jobs.values().any(|job| {
        let part = oracle.rows.part(job.id);
        part.is_some_and(|part| spec::path_in(job, part) == path)
    })
}

/// Bytes go only to the part of a job on the list.
fn written(oracle: &Oracle, op: &StorageOp) -> Result<(), String> {
    let is_listed_part = is_listed_part(oracle, &op.path);
    let is_its = |one: &&Taken| one.part_path().as_deref() == Some(&op.path);
    // A job whose removal is still under way can write till its halt ends,
    // even on a part name an earlier removal freed.
    let is_halting = oracle
        .taken
        .iter()
        .filter(is_its)
        .any(|one| one.outcome == Outcome::Pending && !one.is_halted);
    let is_removed_part = !is_halting
        && oracle.taken.iter().filter(is_its).any(|one| {
            let is_final = matches!(one.outcome, Outcome::Final | Outcome::Cut);
            (is_final || one.is_reported) && !one.is_back
        });
    if is_removed_part && !is_listed_part {
        return Err(format!(
            "{} bytes went to {}, the part of a removed job",
            op.bytes,
            op.path.display()
        ));
    }
    Ok(())
}

/// A call waits at a gate: when it is a removal's work, that work is in
/// flight.
pub fn held(oracle: &mut Oracle, name: &'static str, file: Option<&Path>) {
    if name == "after removal" {
        oracle.coverage.count("held after commit");
    }
    if let Some(file) = file {
        oracle.held_parts.push((name, file.to_owned()));
    }
    if name == "finalize" {
        oracle.meet_placing();
    }
    let Some(file) = file.filter(|_| matches!(name, "trash" | "discard")) else {
        return;
    };
    let live = oracle
        .taken
        .iter()
        .position(|one| !one.is_ended && one.is_work_on(file));
    if let Some(index) = live {
        oracle.taken[index].is_in_flight = true;
        halted(oracle, index, name);
    }
}

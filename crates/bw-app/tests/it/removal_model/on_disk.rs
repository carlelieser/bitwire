//! What the disk's record tells the model: what became of each removed
//! job's data, which file a restore brought back, and that nothing moves,
//! or writes, that no work explains.

use std::path::Path;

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
/// at the finalize can take a name another job has.
fn placed(oracle: &mut Oracle, op: &StorageOp) {
    oracle.placing.remove(&op.path);
    let (Ok(()), Some(to)) = (op.outcome, &op.to) else {
        return;
    };
    let owner = oracle.rows.jobs.values().find(|job| {
        let part = oracle.rows.part(job.id).map(|part| spec::path_in(job, part));
        part.as_deref() == Some(op.path.as_path())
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
    let learned = oracle
        .taken
        .iter_mut()
        .filter(|one| !one.is_ended)
        .any(|one| one.learn(op));
    if learned {
        oracle.coverage.storage(op);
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

/// Bytes go only to the part of a job on the list.
fn written(oracle: &Oracle, op: &StorageOp) -> Result<(), String> {
    let is_listed_part = oracle.rows.jobs.values().any(|job| {
        let part = oracle.rows.part(job.id);
        part.is_some_and(|part| spec::path_in(job, part) == op.path)
    });
    let is_removed_part = oracle.taken.iter().any(|one| {
        let is_final = matches!(one.outcome, Outcome::Final | Outcome::Cut);
        let is_settled = is_final || (one.is_reported && !one.is_back);
        is_settled && one.part_path().as_deref() == Some(&op.path)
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
pub fn held(oracle: &mut Oracle, name: &str, file: Option<&Path>) {
    if name == "after removal" {
        oracle.coverage.count("held after commit");
    }
    if let Some(file) = file.filter(|_| name == "finalize") {
        oracle.placing.insert(file.to_owned());
        oracle.meet_placing();
    }
    let Some(file) = file.filter(|_| matches!(name, "trash" | "discard")) else {
        return;
    };
    let live = oracle.taken.iter_mut().filter(|one| !one.is_ended);
    if let Some(one) = live.into_iter().find(|one| one.is_work_on(file)) {
        one.is_in_flight = true;
    }
}

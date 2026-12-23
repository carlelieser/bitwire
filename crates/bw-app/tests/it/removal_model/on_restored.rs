//! A restore's reply, checked against what the model saw it do: the jobs
//! its transactions brought back, the files that stayed in the Trash, what
//! the removal still holds, and why it stopped.

use std::collections::BTreeSet;
use std::time::Duration;

use bw_app::{AppError, Restored};
use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::JobRecord;

use super::calls::Reply;
use super::oracle::{Open, Oracle};
use super::taken::Taken;

/// A restore call as the model follows it.
#[derive(Clone, Debug)]
pub struct Restoring {
    pub undo: RemovalId,
    pub open: Open,
    /// How many jobs the removal held as it began.
    pub held: usize,
    /// Of those, the jobs it must bring back while no other restore of
    /// the removal runs: a batch still moving their files is waited for.
    pub owed: Vec<JobId>,
    /// No other call used the removal while it ran.
    pub is_alone: bool,
    /// The store refused one of its batches.
    pub is_refused: bool,
    /// Its client went away; the batch it was in runs on.
    pub is_dropped: bool,
}

pub fn answered(oracle: &mut Oracle, n: usize, reply: Reply, now: Duration) -> Result<(), String> {
    let Reply::Restored(outcome) = reply else {
        return Err(format!("restore {n} answered {reply:?}"));
    };
    let restoring = oracle
        .restoring
        .remove(&n)
        .ok_or(format!("restore {n} never began"))?;
    let is_owed_kept = match &*outcome {
        Ok(restored) => restored.failure.is_none(),
        Err(error) => matches!(error, AppError::UnknownRemoval(_)),
    };
    let checked = match *outcome {
        Ok(restored) => restored_jobs(oracle, (n, &restoring), &restored),
        Err(error) => failed(oracle, (n, &restoring), &error),
    };
    let checked = checked.and_then(|()| match is_owed_kept {
        true => paid(oracle, &restoring),
        false => Ok(()),
    });
    if restoring.open == Open::Surely {
        let held = oracle.held(restoring.undo);
        if let Some(undo) = oracle.undos.get_mut(restoring.undo) {
            undo.release(now, held);
        }
    }
    checked
}

fn restored_jobs(
    oracle: &mut Oracle,
    (n, restoring): (usize, &Restoring),
    restored: &Restored,
) -> Result<(), String> {
    let undo = restoring.undo;
    let mut not_back = BTreeSet::new();
    for job in &restored.jobs {
        if claim(oracle, (n, undo), job)? {
            not_back.insert(job.id);
        }
    }
    let unsaid = oracle
        .taken
        .iter_mut()
        .filter(|one| one.is_back && !one.is_claimed);
    for one in unsaid.filter(|one| one.back_by.contains(&n)) {
        one.back_by.retain(|by| *by != n);
        if one.back_by.is_empty() {
            return Err(format!(
                "restore of {undo} brought {} back, and does not say so",
                one.id()
            ));
        }
    }
    let reported: BTreeSet<JobId> = restored.files_not_restored.iter().copied().collect();
    if reported != not_back {
        return Err(format!(
            "files not restored: the reply says {reported:?}; the disk says {not_back:?}"
        ));
    }
    left(oracle, restoring, restored)
}

/// Each job the restore owed is back, or its part went and the removal
/// let it go; a stop or a refusal excuses it. A job still held, its file
/// still moving, is one the restore did not wait for.
fn paid(oracle: &Oracle, restoring: &Restoring) -> Result<(), String> {
    if restoring.is_refused || oracle.stop_began.is_some() {
        return Ok(());
    }
    let is_left = |id: &&JobId| {
        let latest = oracle.taken.iter().rev().find(|one| one.id() == **id);
        latest.is_some_and(|one| one.undo == Some(restoring.undo) && super::oracle::is_held(one))
    };
    match restoring.owed.iter().find(is_left) {
        Some(job) => Err(format!(
            "restore of {} left {job}, which the removal held as it began",
            restoring.undo
        )),
        None => Ok(()),
    }
}

/// Takes `job`, which restore call `n` of `undo` says came back, as the
/// one the store took back for it; whether its file stayed in the Trash.
fn claim(oracle: &mut Oracle, (n, undo): (usize, RemovalId), job: &JobRecord) -> Result<bool, String> {
    let is_its = |one: &&mut Taken| one.id() == job.id && one.is_back && !one.is_claimed;
    let one = oracle
        .taken
        .iter_mut()
        .filter(is_its)
        .find(|one| one.back_by.contains(&n));
    let one = one.ok_or(format!(
        "restore of {undo} says {} came back, and none did for it",
        job.id
    ))?;
    one.is_claimed = true;
    one.back_by = vec![n];
    // A job's checksums are stored apart from its row.
    let stored = one.returned.as_ref().map(|stored| JobRecord {
        checksums: job.checksums.clone(),
        ..stored.clone()
    });
    if stored.as_ref() != Some(job) {
        return Err(format!(
            "restore of {undo} answers {job:?}; the store has {stored:?}"
        ));
    }
    Ok(one.untrash.is_some_and(|untrash| untrash.is_err()))
}

/// What the removal still holds, and the failure that stopped the call.
fn left(oracle: &mut Oracle, restoring: &Restoring, restored: &Restored) -> Result<(), String> {
    let held = oracle.held(restoring.undo);
    let is_known = restoring.is_alone && oracle.is_held_known(restoring.undo);
    if is_known && restored.remaining != held {
        let remaining = restored.remaining;
        return Err(format!(
            "restore says {remaining} remain; the removal holds {held}"
        ));
    }
    let is_failure_seen = restoring.is_refused || oracle.stop_began.is_some();
    match (&restored.failure, is_failure_seen) {
        (Some(failure), false) => Err(format!(
            "restore stopped on {failure}, and nothing the model saw says why"
        )),
        // A removal call that adds to the removal once the restore found it
        // empty leaves jobs the restore never saw.
        (None, _) if restored.remaining > 0 && restoring.is_alone => {
            Err(format!("restore left {} and no failure", restored.remaining))
        }
        _ => {
            oracle.coverage.count("restore answered");
            Ok(())
        }
    }
}

/// A restore that brought nothing back: for a reason the model saw.
fn failed(oracle: &mut Oracle, (n, restoring): (usize, &Restoring), error: &AppError) -> Result<(), String> {
    let is_empty = restoring.held == 0 || restoring.open != Open::Surely;
    let is_justified = match error {
        AppError::UnknownRemoval(_) => is_empty || !restoring.is_alone,
        AppError::Stopping => oracle.stop_began.is_some(),
        AppError::State(_) => restoring.is_refused,
        _ => false,
    };
    if !is_justified {
        return Err(format!(
            "restore of {} failed: {error}, and nothing the model saw says why",
            restoring.undo
        ));
    }
    let came = oracle.taken.iter().filter(|one| one.is_back && !one.is_claimed);
    if let Some(one) = came.into_iter().find(|one| one.back_by == [n]) {
        return Err(format!("restore failed: {error}, and brought {} back", one.id()));
    }
    if matches!(error, AppError::UnknownRemoval(_)) && restoring.open == Open::Not {
        oracle.coverage.count("restore after the window");
    }
    Ok(())
}

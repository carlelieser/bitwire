//! A removal's reply, checked against what the model saw it do: the jobs
//! it took, each skip and its reason, how many files went to the Trash,
//! which data stayed, and whether Undo can bring anything back.

use std::collections::BTreeMap;
use std::time::Duration;

use bw_app::{AppError, Refused, RemovedJobs, Skip, Skipped};
use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::StorageErrorKind;

use super::calls::Reply;
use super::oracle::{Open, Oracle, Removing};
use super::taken::{Outcome, Taken};
use super::undos::Undo;

pub fn answered(oracle: &mut Oracle, n: usize, reply: Reply, now: Duration) -> Result<(), String> {
    let Reply::Removed(outcome) = reply else {
        return Err(format!("removal {n} answered {reply:?}"));
    };
    let removing = oracle
        .removing
        .remove(&n)
        .ok_or(format!("removal {n} never began"))?;
    match *outcome {
        Ok(removed) => {
            claim(oracle, n, &removed.jobs.done)?;
            ordered(&removing, &removed)?;
            skips(oracle, &removing, &removed.jobs.skipped)?;
            oracle.paid(&removed.jobs.skipped)?;
            data(oracle, n, &removed)?;
            undo(oracle, (n, &removing), (removed.undo, now))
        }
        Err(error) => failed(oracle, (n, &removing), (&error, now)),
    }
}

/// The jobs the reply says it took are those the store's transactions
/// took for it, and every one only it can have taken is among them.
fn claim(oracle: &mut Oracle, n: usize, done: &[JobId]) -> Result<(), String> {
    for id in done {
        let one = oracle
            .taken
            .iter_mut()
            .rev()
            .find(|one| one.id() == *id && !one.is_ended);
        let one = one.filter(|one| one.options.iter().any(|(call, _)| *call == n));
        let Some(one) = one else {
            return Err(format!(
                "removal {n} says it took {id}, and no transaction took it for it"
            ));
        };
        one.narrow(|call, _| call == n);
        one.is_reported = true;
    }
    let others = oracle
        .taken
        .iter_mut()
        .filter(|one| !one.is_ended && !done.contains(&one.id()));
    for one in others {
        let was_option = one.options.iter().any(|(call, _)| *call == n);
        one.narrow(|call, _| call != n);
        if was_option && one.options.is_empty() {
            let id = one.id();
            return Err(format!("removal {n} took {id} off the list, and does not say so"));
        }
    }
    Ok(())
}

/// Each id is either taken or skipped, once, and the taken in the order asked.
fn ordered(removing: &Removing, removed: &RemovedJobs) -> Result<(), String> {
    let skipped: Vec<JobId> = removed.jobs.skipped.iter().map(|skip| skip.job).collect();
    let mut answered: Vec<JobId> = removed.jobs.done.iter().chain(&skipped).copied().collect();
    let in_order: Vec<JobId> = removing
        .ids
        .iter()
        .filter(|id| removed.jobs.done.contains(id))
        .copied()
        .collect();
    if in_order != removed.jobs.done {
        return Err(format!(
            "the removed jobs {:?} are not in the order asked",
            removed.jobs.done
        ));
    }
    answered.sort_unstable();
    let mut asked = removing.ids.clone();
    asked.sort_unstable();
    match answered == asked {
        true => Ok(()),
        false => Err(format!("asked {asked:?}; the reply answers for {answered:?}")),
    }
}

/// Each skip has its reason in what the model saw while the call ran.
fn skips(oracle: &mut Oracle, removing: &Removing, skipped: &[Skipped]) -> Result<(), String> {
    for skip in skipped {
        let id = skip.job;
        let is_failed_batch = removing
            .refused
            .zip(removing.batch_of(id))
            .is_some_and(|(at, of)| of >= at);
        let is_justified = match skip.reason {
            Skip::Gone => removing.absent.contains(&id),
            Skip::StateChanged => {
                let seen = [&removing.unfit, &removing.contested, &removing.absent];
                seen.iter().any(|set| set.contains(&id))
            }
            Skip::Failed(Refused::Store) => is_failed_batch,
            Skip::Failed(Refused::Engine) => oracle.stop_began.is_some(),
            _ => false,
        };
        if !is_justified {
            return Err(format!(
                "{id} skipped as {:?}, and nothing the model saw says so",
                skip.reason
            ));
        }
        oracle.coverage.skipped(skip.reason);
    }
    Ok(())
}

/// How many files went to the Trash, and which data stayed, as the disk
/// says: work never begun before a stop's bound stays, and work in flight
/// at it is not reported either way.
fn data(oracle: &mut Oracle, n: usize, removed: &RemovedJobs) -> Result<(), String> {
    let (kept, trashed) = outcomes(oracle, n)?;
    if !kept.is_empty() {
        oracle.coverage.count("data kept");
    }
    let reported: BTreeMap<JobId, StorageErrorKind> = removed.data_kept.iter().copied().collect();
    if reported != kept || removed.data_kept.len() != kept.len() {
        return Err(format!(
            "data kept: the reply says {reported:?}; the disk says {kept:?}"
        ));
    }
    match removed.trashed == trashed {
        true => Ok(()),
        false => Err(format!(
            "{} trashed, says removal {n}; the disk says {trashed}",
            removed.trashed
        )),
    }
}

/// The data call `n` kept, and how many files it moved to the Trash; work
/// still pending as it answers is settled as a stop leaves it.
fn outcomes(oracle: &mut Oracle, n: usize) -> Result<(BTreeMap<JobId, StorageErrorKind>, usize), String> {
    let is_stopping = oracle.stop_began.is_some();
    let mut kept = BTreeMap::new();
    let mut trashed = 0;
    let mine = oracle
        .taken
        .iter_mut()
        .filter(|one| one.call() == Some(n) && !one.is_ended);
    for one in mine {
        let has_work = one.work().is_some_and(super::spec::Work::is_real);
        match (&one.outcome, one.is_in_flight, has_work) {
            (Outcome::Pending, true, _) => one.outcome = Outcome::Cut,
            (Outcome::Pending, false, true) if is_stopping => {
                one.outcome = Outcome::Refused(StorageErrorKind::Other);
                kept.insert(one.id(), StorageErrorKind::Other);
            }
            (Outcome::Pending, ..) => {
                return Err(format!("removal {n} answered before the work on {}", one.id()));
            }
            (Outcome::Refused(kind), ..) => {
                kept.insert(one.id(), *kind);
            }
            // A restore may have brought the file back before the call answered.
            (Outcome::Restorable { is_trashed }, ..) => {
                let was_trashed = *is_trashed || one.untrash.is_some_and(|untrash| untrash.is_ok());
                trashed += usize::from(was_trashed);
            }
            _ => {}
        }
    }
    Ok((kept, trashed))
}

/// Undo is named exactly when it holds a job, and its window starts.
fn undo(
    oracle: &mut Oracle,
    (n, removing): (usize, &Removing),
    (named, now): (Option<RemovalId>, Duration),
) -> Result<(), String> {
    let target = removing.into.or(named);
    let mine = oracle
        .taken
        .iter_mut()
        .filter(|one| one.call() == Some(n) && !one.is_ended);
    let mine: Vec<&mut Taken> = mine.collect();
    let held = mine.iter().filter(|one| super::oracle::is_held(one)).count();
    for one in mine {
        one.undo = target;
    }
    let Some(into) = removing.into else {
        return opened(oracle, named, (held, now));
    };
    if named.is_some_and(|named| named != into) {
        return Err(format!("removal {n} added to {into}, and names {named:?}"));
    }
    if removing.into_open != Open::Surely {
        return Ok(());
    }
    let held = oracle.held(into);
    if oracle.is_held_known(into) && named.is_some() != (held > 0) {
        return Err(format!(
            "removal {into} holds {held} jobs, and the reply names {named:?}"
        ));
    }
    if let Some(undo) = oracle.undos.get_mut(into) {
        undo.release(now, held);
    }
    Ok(())
}

/// A removal the call opened, holding `held` of its jobs.
fn opened(
    oracle: &mut Oracle,
    named: Option<RemovalId>,
    (held, now): (usize, Duration),
) -> Result<(), String> {
    if named.is_some() != (held > 0) {
        return Err(format!(
            "the removal holds {held} jobs, and the reply names {named:?}"
        ));
    }
    let Some(named) = named else {
        return Ok(());
    };
    if oracle.undos.get(named).is_some() {
        return Err(format!("a new removal is named {named}, as an earlier one was"));
    }
    let mut undo = Undo::new(named);
    undo.uses = 1;
    undo.release(now, held);
    oracle.undos.0.push(undo);
    Ok(())
}

/// A call that failed: only for a reason the model saw, and it took nothing.
fn failed(
    oracle: &mut Oracle,
    (n, removing): (usize, &Removing),
    (error, now): (&AppError, Duration),
) -> Result<(), String> {
    let is_justified = match error {
        AppError::UnknownRemoval(id) => removing.into == Some(*id) && removing.into_open != Open::Surely,
        AppError::Stopping => oracle.stop_began.is_some(),
        AppError::State(_) => removing.refused == Some(0),
        _ => false,
    };
    if !is_justified {
        return Err(format!(
            "removal {n} failed: {error}, and nothing the model saw says why"
        ));
    }
    claim(oracle, n, &[])?;
    oracle.coverage.count("call failed");
    let into = removing.into.filter(|_| removing.into_open == Open::Surely);
    if let Some(into) = into {
        let held = oracle.held(into);
        if let Some(undo) = oracle.undos.get_mut(into) {
            undo.release(now, held);
        }
    }
    Ok(())
}

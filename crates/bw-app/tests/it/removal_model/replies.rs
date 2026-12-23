//! What the model learns from each call that ended, and the checks on a
//! reply itself (I3, I4).

use std::time::Duration;

use bw_app::{AppError, Data, RemovedJobs, Restored};
use bw_core::ids::RemovalId;
use bw_core::job::{PauseReason, State};

use super::calls::{Ended, Expected, Kind, Reply};
use super::oracle::{Oracle, Undo, keeps_by};

/// Learns from `ended`; a reply that breaks an invariant is an error.
pub fn learn(oracle: &mut Oracle, ended: Ended, now: Duration) -> Result<(), String> {
    match ended {
        Ended::Panicked(panic) => Err(format!("a call panicked: {panic}")),
        // Its batch in hand runs on, so what the removal holds is unknown.
        Ended::Dropped(Kind::Restore { undo, expected }) => {
            if expected.is_some() {
                unpin(oracle, undo);
            }
            if let Some(undo) = oracle.undo_mut(undo) {
                undo.held = None;
            }
            Ok(())
        }
        Ended::Dropped(Kind::Remove { into: Some(undo), .. }) => {
            if let Some(undo) = oracle.undo_mut(undo) {
                undo.held = None;
            }
            Ok(())
        }
        Ended::Dropped(_) => Ok(()),
        Ended::Answered(kind, reply) => answered(oracle, kind, reply, now),
    }
}

fn answered(oracle: &mut Oracle, kind: Kind, reply: Reply, now: Duration) -> Result<(), String> {
    match (kind, reply) {
        (Kind::Remove { data, .. }, Reply::Removed(removed)) => match *removed {
            Ok(removed) => removed_jobs(oracle, &removed, data, now),
            Err(_) => Ok(()),
        },
        (Kind::Restore { undo, expected }, Reply::Restored(outcome)) => {
            if expected.is_some() {
                unpin(oracle, undo);
            }
            restored(oracle, (undo, expected), *outcome, now)
        }
        (Kind::Pause, Reply::Paused(Ok(paused))) => {
            let by_person = paused.done.iter().filter(|job| is_paused_by_person(job.state));
            oracle.paused.extend(by_person.map(|job| job.id));
            Ok(())
        }
        (Kind::Resume, Reply::Resumed(Ok(resumed))) => {
            for job in &resumed.done {
                oracle.paused.remove(&job.id);
            }
            Ok(())
        }
        (Kind::Add { link }, Reply::Added(added)) => match *added {
            Ok(added) => added_name(oracle, (&link, &added.name), now),
            Err(_) => Ok(()),
        },
        _ => Ok(()),
    }
}

/// I3: an add never takes the name of a job Undo surely holds.
fn added_name(oracle: &Oracle, (link, name): (&str, &str), now: Duration) -> Result<(), String> {
    let held = oracle.surely_held(now);
    let taken = held
        .iter()
        .find(|gone| gone.record.input.to_string() == link && gone.record.name == name);
    match taken {
        Some(gone) => Err(format!(
            "I3: an add took {name}, the name of {}, which Undo holds",
            gone.record.id
        )),
        None => Ok(()),
    }
}

fn is_paused_by_person(state: State) -> bool {
    matches!(
        state,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    )
}

fn removed_jobs(oracle: &mut Oracle, removed: &RemovedJobs, data: Data, now: Duration) -> Result<(), String> {
    let mut kept = 0;
    let mut is_known = true;
    for job in &removed.jobs.done {
        // A restore may have brought it back before this reply was read.
        let Some(gone) = oracle.gone.get_mut(job) else {
            is_known = false;
            continue;
        };
        let has_kept_data = removed.data_kept.iter().any(|(id, _)| id == job);
        let keeps = has_kept_data || keeps_by(&gone.record, data).unwrap_or(false);
        gone.keeps = Some(keeps);
        gone.undo = removed.undo.filter(|_| keeps);
        kept += usize::from(keeps);
        is_known &= gone.keeps.is_some();
    }
    let Some(id) = removed.undo else {
        return match kept {
            0 => Ok(()),
            _ => Err(format!(
                "I3: {kept} removed jobs can come back, and the reply has no undo"
            )),
        };
    };
    match oracle.undo_mut(id) {
        Some(undo) => {
            undo.held = undo.held.filter(|_| is_known).map(|held| held + kept);
            undo.started = now;
        }
        None => oracle.undos.push(Undo {
            id,
            held: Some(kept),
            started: now,
            pinned: 0,
            touched: 0,
            is_spent: false,
        }),
    }
    Ok(())
}

fn unpin(oracle: &mut Oracle, undo: RemovalId) {
    if let Some(undo) = oracle.undo_mut(undo) {
        undo.pinned = undo.pinned.saturating_sub(1);
    }
}

/// The checks on a restore's reply: its counts add up to what the removal
/// held (I4), and a removal surely open came back (I3).
fn restored(
    oracle: &mut Oracle,
    (undo, expected): (RemovalId, Option<Expected>),
    outcome: Result<Restored, AppError>,
    now: Duration,
) -> Result<(), String> {
    let touched = oracle
        .undos
        .iter()
        .find(|one| one.id == undo)
        .map(|one| one.touched);
    let is_alone_still = expected.is_some_and(|expected| Some(expected.touched) == touched);
    let is_held_known = expected.is_some_and(|expected| expected.held.is_some());
    let restored = match outcome {
        Err(AppError::UnknownRemoval(_)) if is_alone_still && is_held_known => {
            return Err(format!("I3: removal {undo} was open, and restore found none"));
        }
        Err(_) => return Ok(()),
        Ok(restored) => restored,
    };
    let count = restored.jobs.len();
    if restored.remaining > 0 && restored.failure.is_none() {
        return Err(format!(
            "I4: restore stopped with {} left and no error",
            restored.remaining
        ));
    }
    let held = expected
        .and_then(|expected| expected.held)
        .filter(|_| is_alone_still);
    if let Some(held) = held.filter(|held| count + restored.remaining != *held) {
        let remaining = restored.remaining;
        return Err(format!(
            "I4: {count} restored + {remaining} remaining, but the removal held {held}"
        ));
    }
    oracle
        .files_not_restored
        .extend(restored.files_not_restored.iter().copied());
    if let Some(undo) = oracle.undo_mut(undo) {
        undo.held = undo.held.map(|_| restored.remaining);
        undo.is_spent = restored.remaining == 0;
        undo.started = now;
    }
    Ok(())
}

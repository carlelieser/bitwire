//! What must hold after every step, checked against the store and the
//! disk as the fakes have them and what the model learned.

use super::det::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bw_core::job::State;

use super::fence::Gate;
use super::oracle::Oracle;
use super::spec::{self, Work};
use super::taken::{Outcome, Taken};
use super::world::World;

/// How long a stop may take on the engine's clock (ARCHITECTURE §2).
pub const STOP_BOUND: Duration = Duration::from_secs(2);

pub fn check(world: &World, oracle: &Oracle, is_stop_live: bool) -> Result<(), String> {
    let now = world.clock.elapsed();
    names(oracle, now)?;
    slots(world, oracle)?;
    placed(oracle, now)?;
    listed_by_events(world, oracle)?;
    stopped_in_time(world, oracle, is_stop_live)
}

/// Every job on the list and every job Undo surely holds has a name of
/// its own on disk, as the volume compares names. A finished job holds its
/// name through its file alone (ARCHITECTURE §7.5), so one whose file is
/// not in its folder, such as one Undo could not bring back from the
/// Trash, holds none, even once another job's file has the name.
fn names(oracle: &Oracle, now: Duration) -> Result<(), String> {
    let mut owners = HashMap::default();
    let files = oracle.disk.files();
    let is_file_its =
        |id, path: &PathBuf| files.contains(path) && oracle.placed_by.get(path).is_none_or(|by| *by == id);
    let listed = oracle
        .rows
        .jobs
        .values()
        .map(|job| (job, spec::path_in(job, &job.name)));
    let listed = listed.filter(|(job, path)| job.state != State::Complete || is_file_its(job.id, path));
    let listed = listed.map(|(job, path)| (job.id, path));
    // A fault of the engine outside removals, which the model excuses: a
    // finished job back without its file holds no name, so another job's
    // file can take it, and the job keeps claiming it when removed again.
    let held = oracle
        .surely_held(now)
        .into_iter()
        .filter(|one| !one.is_file_away);
    let held = held.map(|one| (one.id(), one.file()));
    for (id, path) in listed.chain(held) {
        let other = owners.insert(oracle.fold(&path), id).filter(|other| *other != id);
        let other = other.filter(|other| !oracle.numbered.contains(other) && !oracle.numbered.contains(&id));
        if let Some(other) = other {
            return Err(format!("{id} and {other} both have the name {}", path.display()));
        }
    }
    Ok(())
}

/// No queue runs more jobs than it has slots.
fn slots(world: &World, oracle: &Oracle) -> Result<(), String> {
    for (queue, slots) in world.queues.iter().zip(&world.slots) {
        let jobs = oracle.rows.jobs.values().filter(|job| job.queue == *queue);
        let running = jobs.filter(|job| spec::holds_slot(job.state)).count();
        if running > usize::from(*slots) {
            return Err(format!("{running} jobs hold the {slots} slots of {queue}"));
        }
    }
    Ok(())
}

/// Each removed job's data is where its choice and the disk's answers put
/// it: in the Trash, in its folder, or gone.
fn placed(oracle: &Oracle, now: Duration) -> Result<(), String> {
    let (files, parts) = (oracle.disk.files(), oracle.disk.parts());
    let is_named = |one: &&Taken| {
        let is_closed = one
            .undo
            .is_some_and(|undo| oracle.undos.is_surely_closed(undo, now));
        !one.is_back && !is_closed
    };
    for one in oracle.taken.iter().filter(is_named) {
        let file = one.file();
        let is_file_there = files.contains(&file) && !is_had_by_another(oracle, &file, one);
        let wrong = match (&one.outcome, one.work()) {
            (Outcome::Restorable { is_trashed: true }, _) if is_file_there => Some("left in its folder"),
            (Outcome::Restorable { is_trashed: true }, _) if !oracle.disk.is_in_trash(&file) => {
                Some("not in the Trash")
            }
            (Outcome::Restorable { is_trashed: false }, Some(Work::Nothing))
                if is_kept_here(one) && !files.contains(&file) =>
            {
                Some("gone from its folder")
            }
            (Outcome::Refused(_), Some(Work::Trash(_))) if !one.is_file_away && !files.contains(&file) => {
                Some("gone from its folder")
            }
            (Outcome::Final, Some(Work::DeletePart(part)))
                if parts.contains(part) && !is_had_by_another(oracle, part, one) =>
            {
                Some("a part still there")
            }
            _ => None,
        };
        if let Some(wrong) = wrong {
            return Err(format!(
                "{} removed ({:?}): its data is {wrong}",
                one.id(),
                one.outcome
            ));
        }
    }
    Ok(())
}

/// Whether a job besides `one` has its file or part at `path`: one on the
/// list, or one removed whose data stays where it was.
fn is_had_by_another(oracle: &Oracle, path: &Path, one: &Taken) -> bool {
    let listed = oracle.rows.jobs.values().any(|job| {
        let part = oracle.rows.part(job.id).map(|part| spec::path_in(job, part));
        spec::path_in(job, &job.name) == path || part.as_deref() == Some(path)
    });
    let is_staying = |other: &&Taken| {
        let stays = !matches!(
            other.outcome,
            Outcome::Final | Outcome::Restorable { is_trashed: true }
        );
        let is_same = other.id() == one.id() && other.record.name == one.record.name;
        stays && !is_same && !other.is_back
    };
    let removed = oracle
        .taken
        .iter()
        .filter(is_staying)
        .any(|other| other.file() == path || other.part_path().as_deref() == Some(path));
    listed || removed
}

fn is_kept_here(one: &Taken) -> bool {
    one.record.state == State::Complete && !one.record.is_file_replaced && !one.is_file_away
}

/// A client listening to events lists what the store lists, once no
/// event waits behind a gate.
fn listed_by_events(world: &World, oracle: &Oracle) -> Result<(), String> {
    let is_waiting = world.gates.held().contains(&Gate::AfterRemoval);
    if !oracle.is_alive || is_waiting {
        return Ok(());
    }
    let shown: Vec<_> = oracle.mirror.listed.keys().collect();
    let missing = oracle.rows.jobs.keys().find(|id| !shown.contains(id));
    let extra = shown.iter().find(|id| !oracle.rows.has(***id));
    match (missing, extra) {
        (Some(id), _) => Err(format!("events: {id} is listed, and no event added it")),
        (_, Some(id)) => Err(format!("events: {id} is gone, and no event removed it")),
        _ => Ok(()),
    }
}

/// A stop returns within its bound of the engine's clock, unless the
/// store, or a transfer's own finalize, is held.
fn stopped_in_time(world: &World, oracle: &Oracle, is_stop_live: bool) -> Result<(), String> {
    let Some(began) = oracle.stop_began.filter(|_| is_stop_live) else {
        return Ok(());
    };
    let is_store_held = world.gates.is_closed(true);
    let is_finalize_held = world.gates.held().contains(&Gate::Finalize);
    let is_late = world.clock.elapsed() >= began + STOP_BOUND;
    match is_late && !is_store_held && !is_finalize_held {
        true => Err(format!("the stop asked at {began:?} has not returned")),
        false => Ok(()),
    }
}

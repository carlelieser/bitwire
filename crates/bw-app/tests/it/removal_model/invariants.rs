//! What must hold after every step, checked against the store and the
//! disk as the fakes have them and what the model learned.

use super::det::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bw_core::job::State;
use bw_core::ports::JobRecord;

use super::fence::{Gate, is_store_gate};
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
    admitted(world, oracle)?;
    placed(oracle, now)?;
    listed_by_events(world, oracle)?;
    answered_in_time(world, oracle)?;
    stopped_in_time(world, oracle, is_stop_live)
}

/// Every wait of a removal or a restore but its commit ends within a
/// stop's bound (ARCHITECTURE §9.2), so once the bound passed each call
/// has answered, unless the store holds one.
fn answered_in_time(world: &World, oracle: &Oracle) -> Result<(), String> {
    let Some(began) = oracle.stop_began.filter(|_| oracle.is_alive) else {
        return Ok(());
    };
    if world.clock.elapsed() < began + STOP_BOUND || is_store_held(world) {
        return Ok(());
    }
    let removing = oracle.removing.iter().filter(|(_, one)| !one.is_dropped);
    let restoring = oracle.restoring.iter().filter(|(_, one)| !one.is_dropped);
    let pending = removing.map(|(n, _)| n).chain(restoring.map(|(n, _)| n)).min();
    match pending {
        Some(n) => Err(format!(
            "call {n} has not answered, past the bound of the stop asked at {began:?}"
        )),
        None => Ok(()),
    }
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

/// While the engine runs and only calls to the disk are held, which hold
/// no lock a start needs, no queue has a free slot and a queued job it
/// could start: a job a removal names is passed over, so the slot goes to
/// the next (ARCHITECTURE §6.1).
fn admitted(world: &World, oracle: &Oracle) -> Result<(), String> {
    let is_running = oracle.is_alive && oracle.stop_began.is_none();
    // A fault of main the model excuses: a start whose write the store
    // refused leaves its slot unused until something else frees one.
    let is_free_to_start =
        oracle.stranded.is_empty() && world.gates.held().into_iter().all(|gate| !is_store_gate(gate));
    if !is_running || !is_free_to_start {
        return Ok(());
    }
    let is_named = |id| {
        oracle
            .removing
            .values()
            .any(|removing| removing.ids.contains(&id))
    };
    for (queue, slots) in world.queues.iter().zip(&world.slots) {
        let mut jobs = oracle.rows.jobs.values().filter(|job| job.queue == *queue);
        // A transfer paused while it places its file runs on, as in main,
        // and its slot with it, whatever its job's state; so does one paused
        // as it verified, which waits for a file being placed to judge its own.
        let is_finalizing = world.gates.held().contains(&Gate::Finalize);
        let is_placing = |job: &&JobRecord| {
            let is_waiting = is_finalizing && oracle.verify_paused.contains(&job.id);
            oracle.is_placing(job.id) || is_waiting
        };
        let holding = jobs
            .clone()
            .filter(|job| spec::holds_slot(job.state) || is_placing(job))
            .count();
        let stopping = oracle.taken.iter().filter(|one| is_stopping(oracle, one, *queue));
        let holding = holding + stopping.count();
        // A job whose last transfer runs on starts only once it ends.
        let waiting = jobs.find(|job| job.state == State::Queued && !is_named(job.id) && !is_placing(job));
        if let Some(job) = waiting.filter(|_| holding < usize::from(*slots)) {
            return Err(format!(
                "{} waits in {queue} with {holding} of its {slots} slots held",
                job.id
            ));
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
/// store, or a disk call of a transfer, is held: the stop waits for each
/// transfer to end, as main does.
fn stopped_in_time(world: &World, oracle: &Oracle, is_stop_live: bool) -> Result<(), String> {
    let Some(began) = oracle.stop_began.filter(|_| is_stop_live) else {
        return Ok(());
    };
    let is_store_held = is_store_held(world);
    let is_transfer_held = world.gates.held().contains(&Gate::Finalize) || is_part_held(oracle);
    let is_late = world.clock.elapsed() >= began + STOP_BOUND;
    match is_late && !is_store_held && !is_transfer_held {
        true => Err(format!("the stop asked at {began:?} has not returned")),
        false => Ok(()),
    }
}

/// Whether `one`, off the list, holds its slot in `queue` till its
/// transfer lets go: its batch halts the transfer before any work on the
/// data, and ends before its call answers; the transfer may wait at a gate
/// on its part till then.
fn is_stopping(oracle: &Oracle, one: &super::taken::Taken, queue: bw_core::ids::QueueId) -> bool {
    let is_held = one
        .part_path()
        .is_some_and(|part| oracle.held_parts.iter().any(|(_, path)| *path == part));
    let is_waited_for = !one.is_halted && (!one.is_reported || is_held) && !one.is_ended;
    is_waited_for && one.record.queue == queue && spec::holds_slot(one.record.state)
}

/// Whether the store holds a call: a gate armed holds none till a call
/// reaches it.
fn is_store_held(world: &World) -> bool {
    world.gates.held().into_iter().any(is_store_gate)
}

/// Whether a disk call a transfer makes on its job's part waits at a gate;
/// the Trash's calls are a removal's or a restore's. A job taken off the
/// list while its transfer's call waits keeps that transfer, which a stop
/// waits for (main fault 5), unless the call is the removal's own work.
pub fn is_part_held(oracle: &Oracle) -> bool {
    let is_transfers = |name: &str| !matches!(name, "trash" | "restore");
    let listed = oracle.rows.jobs.values().filter_map(|job| {
        let part = oracle.rows.part(job.id)?;
        Some(spec::path_in(job, part))
    });
    let taken = oracle
        .taken
        .iter()
        .filter(|one| !one.is_in_flight && !one.is_ended)
        .filter_map(super::taken::Taken::part_path);
    let parts: Vec<std::path::PathBuf> = listed.chain(taken).collect();
    let is_held = |(name, path): &(&str, std::path::PathBuf)| is_transfers(name) && parts.contains(path);
    oracle.held_parts.iter().any(is_held)
}

//! The invariants checked after every step, against the store, the disk,
//! and the oracle.

use std::collections::HashSet;

use bw_app::{AddJob, NewJob, PreviewRow};
use bw_core::api::names::NamePreview;
use bw_core::ids::JobId;
use bw_core::job::{PauseReason, State};
use bw_core::path::TargetPath;
use bw_core::ports::{JobRecord, StatePort, StoragePort};
use bw_core::scheduler::holds_slot;

use super::calls::{Calls, Kind};
use super::oracle::{Gone, Oracle};
use super::steps::Gates;
use super::world::{World, path_of};

/// Names a step checks are reserved at most, of the jobs Undo holds.
const NAMES_CHECKED: usize = 12;

pub async fn check(world: &World, oracle: &Oracle, calls: &Calls, gates: &Gates) -> Result<(), String> {
    let listed = world.listed().await;
    for job in &listed {
        data_of_listed(world, oracle, job).await?;
    }
    held_by_undo(world, oracle, gates).await?;
    if !is_liveness_unknowable(gates) {
        liveness(world, calls, &listed).await?;
    }
    pauses(oracle, &listed)?;
    shadow(oracle, &listed)
}

/// I1 and I2: a job on the list has the data its record claims, and its
/// file is where it was.
async fn data_of_listed(world: &World, oracle: &Oracle, job: &JobRecord) -> Result<(), String> {
    let id = job.id;
    if job.state == State::Complete {
        let is_owned = !job.is_file_replaced && !oracle.files_not_restored.contains(&id);
        if is_owned && world.storage.file(&path_of(&job.name)).is_none() {
            return Err(format!("I2: {id} is on the list and its file is gone"));
        }
        return Ok(());
    }
    let part = part_size(world, job).await;
    if job.completed_bytes > part {
        let claimed = job.completed_bytes;
        return Err(format!(
            "I1: {id} claims {claimed} bytes and its part holds {part}"
        ));
    }
    Ok(())
}

async fn part_size(world: &World, job: &JobRecord) -> u64 {
    let resources = world.state.resources(job.id).await.expect("resources");
    let name = resources.first().map_or(&job.name, |resource| &resource.name);
    let target = TargetPath::new(path_of(name)).expect("target");
    let size = world.storage.part_size(&target).await.expect("part size");
    size.unwrap_or(0)
}

/// I3: a job Undo must hold is off the list, its name reserved, and its
/// data where the removal left it.
async fn held_by_undo(world: &World, oracle: &Oracle, gates: &Gates) -> Result<(), String> {
    let mut held = oracle.surely_held(world.clock.elapsed());
    held.sort_by_key(|gone| gone.record.id);
    for gone in &held {
        data_of_held(world, gone).await?;
    }
    let mut named: Vec<&Gone> = held
        .iter()
        .filter(|gone| !world.fillers.contains(&gone.record.id))
        .copied()
        .collect();
    named.extend(
        held.iter()
            .filter(|gone| world.fillers.contains(&gone.record.id))
            .take(3),
    );
    named.truncate(NAMES_CHECKED);
    // Naming reads the jobs and the queues, so a held read may catch it.
    if gates.is_read_held {
        return Ok(());
    }
    names_reserved(world, &named).await
}

async fn data_of_held(world: &World, gone: &Gone) -> Result<(), String> {
    let job = &gone.record;
    if job.state == State::Complete {
        let path = path_of(&job.name);
        let is_kept = world.storage.file(&path).is_some() || world.storage.trashed(&path).is_some();
        return match is_kept {
            true => Ok(()),
            false => Err(format!("I3: {} is held by Undo and its file is lost", job.id)),
        };
    }
    let part = part_size(world, job).await;
    if job.completed_bytes > part {
        let id = job.id;
        return Err(format!(
            "I3: {id} is held by Undo with {} bytes, and its part holds {part}",
            job.completed_bytes
        ));
    }
    Ok(())
}

async fn names_reserved(world: &World, held: &[&Gone]) -> Result<(), String> {
    let rows = held.iter().map(|gone| PreviewRow {
        job: NewJob {
            name: Some(gone.record.name.clone()),
            ..NewJob::from(AddJob {
                input: gone.record.input.clone(),
                directory: None,
                queue: None,
            })
        },
        suggested_name: None,
        media_type: None,
    });
    let previews = world.engine.preview_names(rows.collect()).await.expect("preview");
    for (gone, preview) in held.iter().zip(previews) {
        if !matches!(preview, NamePreview::SaveAs { numbered: true, .. }) {
            let id = gone.record.id;
            return Err(format!(
                "I3: {id} is held by Undo, and an add would take its name: {preview:?}"
            ));
        }
    }
    Ok(())
}

fn is_liveness_unknowable(gates: &Gates) -> bool {
    let is_store_odd = gates.is_refusing || gates.has_refused;
    is_store_odd || gates.is_read_held || gates.is_stopping
}

/// I5: no queue has a free slot while a job it could start waits, unless
/// a removal running names that job.
async fn liveness(world: &World, calls: &Calls, listed: &[JobRecord]) -> Result<(), String> {
    let marked: HashSet<JobId> = calls
        .live
        .iter()
        .filter_map(|call| match &call.kind {
            Kind::Remove { ids, .. } => Some(ids.iter().copied()),
            _ => None,
        })
        .flatten()
        .collect();
    for queue in world.state.queues().await.expect("queues") {
        let of_it = || listed.iter().filter(move |job| job.queue == queue.id);
        let used = of_it().filter(|job| holds_slot(job.state)).count();
        let waiting = of_it()
            .filter(|job| job.state == State::Queued && !marked.contains(&job.id))
            .count();
        let is_free = used < usize::from(queue.max_active);
        if is_free && waiting > 0 && !queue.is_paused {
            return Err(format!(
                "I5: queue {} has {used} of {} slots taken and {waiting} queued jobs wait",
                queue.name, queue.max_active
            ));
        }
    }
    Ok(())
}

/// I6: a job the person paused stays paused by the person.
fn pauses(oracle: &Oracle, listed: &[JobRecord]) -> Result<(), String> {
    for job in listed.iter().filter(|job| oracle.paused.contains(&job.id)) {
        if !matches!(
            job.state,
            State::Paused {
                reason: PauseReason::User,
                ..
            }
        ) {
            return Err(format!(
                "I6: {} was paused by the person and is {:?}",
                job.id, job.state
            ));
        }
    }
    Ok(())
}

/// I7: the list the events tell is the store's.
fn shadow(oracle: &Oracle, listed: &[JobRecord]) -> Result<(), String> {
    for job in listed {
        match oracle.shadow.get(&job.id) {
            Some(state) if *state == job.state => {}
            told => {
                return Err(format!(
                    "I7: {} is {:?}, and the events say {told:?}",
                    job.id, job.state
                ));
            }
        }
    }
    if oracle.shadow.len() != listed.len() {
        let ids: HashSet<JobId> = listed.iter().map(|job| job.id).collect();
        let extra: Vec<&JobId> = oracle.shadow.keys().filter(|id| !ids.contains(id)).collect();
        return Err(format!("I7: the events list {extra:?}, which the store does not"));
    }
    Ok(())
}

//! What a transaction tells the model: which removal took which jobs, and
//! with what work for their data; which restore brought which back, and
//! whether each came back as it should.

use std::time::Duration;

use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;
use bw_core::ports::{JobRecord, StateWrite};

use super::det::HashMap;
use super::oracle::{Oracle, Restoring};
use super::spec;
use super::taken::{Outcome, Taken};
use super::truth::Landed;

pub fn landed(
    oracle: &mut Oracle,
    (writes, is_refused): (&[StateWrite], bool),
    now: Duration,
) -> Result<(), String> {
    if is_refused {
        refused(oracle, writes);
        return Ok(());
    }
    let landed = oracle.rows.apply(writes);
    if oracle.owed.apply(writes) {
        oracle.coverage.count("owed cleared by a removal");
    }
    let ids: Vec<JobId> = landed.removed.iter().map(|(job, _)| job.id).collect();
    for (record, part) in &landed.removed {
        took(oracle, (record, part.as_deref()), (&ids, now))?;
        let one = oracle.taken.last().expect("just taken");
        super::owed::check_took(oracle, one)?;
    }
    for record in &landed.added {
        came_back(oracle, record)?;
    }
    super::owed::check_listed(oracle)?;
    changed(oracle, &landed);
    Ok(())
}

/// The store refused a removal's batch, or a restore's.
fn refused(oracle: &mut Oracle, writes: &[StateWrite]) {
    let deleted: Vec<JobId> = writes
        .iter()
        .filter_map(|write| match write {
            StateWrite::DeleteJob(id) => Some(*id),
            _ => None,
        })
        .collect();
    for removing in oracle.removing.values_mut() {
        let batch = deleted.iter().filter_map(|id| removing.batch_of(*id)).min();
        removing.refused = match (removing.refused, batch) {
            (Some(first), Some(batch)) => Some(first.min(batch)),
            (first, batch) => first.or(batch),
        };
    }
    let is_held = |id: JobId| oracle.taken.iter().any(|one| one.id() == id && !one.is_back);
    let is_put_back = writes
        .iter()
        .any(|write| matches!(write, StateWrite::PutJob(job) if is_held(job.id)));
    let own = writes.iter().filter_map(|write| match write {
        StateWrite::PutJob(job) if !is_held(job.id) => Some(job.id),
        _ => None,
    });
    let own: Vec<JobId> = own.collect();
    if deleted.is_empty() {
        oracle.stranded.extend(own);
    }
    if deleted.is_empty() && is_put_back {
        for restoring in oracle.restoring.values_mut() {
            restoring.is_refused = true;
        }
    }
}

/// Whether the restore that last brought job `id` back left its file in
/// the Trash.
fn is_file_away(oracle: &Oracle, id: JobId) -> bool {
    let before = oracle.taken.iter().rev().find(|one| one.id() == id);
    before.is_some_and(|one| one.is_file_away || one.untrash.is_some_and(|untrash| untrash.is_err()))
}

/// A transaction took `record` off the list with the jobs of `ids`: the
/// removal calls that can have done it, and the work each gives its data.
fn took(
    oracle: &mut Oracle,
    (record, part): (&JobRecord, Option<&str>),
    (ids, now): (&[JobId], Duration),
) -> Result<(), String> {
    let options: Vec<(usize, spec::Work)> = oracle
        .removing
        .iter()
        .filter(|(_, removing)| removing.ids.contains(&record.id) && removing.batches_together(ids))
        .filter(|(_, removing)| spec::admits(removing.expect, record.state))
        .map(|(n, removing)| (*n, spec::work(record, part, removing.data)))
        .collect();
    if options.is_empty() {
        return Err(format!(
            "{} ({:?}) left the list, and no removal running could take it",
            record.id, record.state
        ));
    }
    // A job the removal takes is the pause's to skip, not to pause later.
    oracle.pausing.took(record.id);
    let mut taken = new_taken(oracle, (record, part), options);
    taken.at = now;
    taken.batch = ids.to_vec();
    taken.narrow(|_, _| true);
    oracle.coverage.took(record);
    let naming = oracle
        .removing
        .values_mut()
        .filter(|removing| removing.ids.contains(&record.id));
    naming.for_each(|removing| {
        removing.absent.insert(record.id);
    });
    oracle.taken.push(taken);
    Ok(())
}

/// `record`, just taken off the list with `part`, by one of the removal
/// calls of `options`; its removal is known when they all name the same.
fn new_taken(
    oracle: &Oracle,
    (record, part): (&JobRecord, Option<&str>),
    options: Vec<(usize, spec::Work)>,
) -> Taken {
    let intos: Vec<_> = options.iter().map(|(n, _)| oracle.undo_of(*n)).collect();
    let undo = intos
        .first()
        .copied()
        .flatten()
        .filter(|_| intos.windows(2).all(|two| two[0] == two[1]));
    Taken {
        record: record.clone(),
        part: part.map(str::to_owned),
        options,
        outcome: Outcome::Pending,
        is_prepared: false,
        is_in_flight: false,
        undo,
        is_back: false,
        returned: None,
        back_by: Vec::new(),
        is_ended: false,
        is_reported: false,
        is_claimed: false,
        is_file_away: is_file_away(oracle, record.id),
        untrash: None,
        unsure: Vec::new(),
        at: Duration::ZERO,
        is_own_removal: intos.iter().all(Option::is_none),
        batch: Vec::new(),
        is_halted: false,
    }
}

/// A job came onto the list: a new one, or one a restore brought back,
/// which must come back as it was, queued again if it was running.
fn came_back(oracle: &mut Oracle, record: &JobRecord) -> Result<(), String> {
    let has_clips = oracle.has_clips;
    let Some(one) = oracle
        .taken
        .iter_mut()
        .find(|one| one.id() == record.id && !one.is_back)
    else {
        return Ok(());
    };
    if !super::oracle::is_held(one) {
        let outcome = &one.outcome;
        return Err(format!(
            "{} came back, and its removal was final ({outcome:?})",
            record.id
        ));
    }
    one.is_back = true;
    one.returned = Some(record.clone());
    let expected = spec::returning(&one.record);
    if let Some(field) = differs(&expected, record, has_clips) {
        return Err(format!("{} came back with {field} changed", record.id));
    }
    let by = restores_of(&oracle.restoring, one.undo);
    let Some((_, first)) = by.first().copied() else {
        return Err(format!(
            "{} came back, and no restore of its removal runs",
            record.id
        ));
    };
    if by.iter().all(|(_, undo)| *undo == first) {
        one.undo = Some(first);
    }
    one.back_by = by.into_iter().map(|(n, _)| n).collect();
    oracle.coverage.count("restored");
    if one.record.category == super::world::CLIPS && has_clips == Some(false) {
        oracle.coverage.count("category dropped");
    }
    Ok(())
}

/// The restores running that can bring back a job of removal `undo`, each
/// with the removal it restores.
fn restores_of(restoring: &HashMap<usize, Restoring>, undo: Option<RemovalId>) -> Vec<(usize, RemovalId)> {
    let can_restore = |restoring: &&Restoring| undo.is_none_or(|undo| undo == restoring.undo);
    let by = restoring.iter().filter(|(_, restoring)| can_restore(restoring));
    by.map(|(n, restoring)| (*n, restoring.undo)).collect()
}

/// The first field `came` has that a job coming back as `expected` would not.
fn differs(expected: &JobRecord, came: &JobRecord, has_clips: Option<bool>) -> Option<&'static str> {
    let is_clips = expected.category == super::world::CLIPS;
    let is_category_right = match (is_clips, has_clips) {
        (true, None) => true,
        (true, Some(false)) => came.category != expected.category,
        _ => came.category == expected.category,
    };
    let checks = [
        ("state", expected.state == came.state),
        ("name", expected.name == came.name),
        ("queue", expected.queue == came.queue),
        ("category", is_category_right),
        ("folder", expected.directory == came.directory),
        ("link", expected.input == came.input),
        ("bytes", expected.completed_bytes == came.completed_bytes),
        ("size", expected.total_bytes == came.total_bytes),
        (
            "run times",
            (expected.started_at, expected.retry_at) == (came.started_at, came.retry_at),
        ),
    ];
    checks
        .into_iter()
        .find(|(_, is_same)| !is_same)
        .map(|(field, _)| field)
}

/// A removal that saw a job outside the group it confirmed may skip it.
fn changed(oracle: &mut Oracle, landed: &Landed) {
    for record in &landed.changed {
        if record.state == State::Starting && is_passed_over(oracle, record) {
            oracle.coverage.count("slot passed a mark");
        }
    }
    for record in landed.changed.iter().chain(&landed.added) {
        for removing in oracle.removing.values_mut() {
            let is_named = removing.ids.contains(&record.id);
            if is_named && !spec::admits(removing.expect, record.state) {
                removing.unfit.insert(record.id);
            }
        }
    }
}

/// Whether `record` starts while a job queued ahead of it waits on a
/// removal that named it.
fn is_passed_over(oracle: &Oracle, record: &JobRecord) -> bool {
    let is_named = |id| {
        oracle
            .removing
            .values()
            .any(|removing| removing.ids.contains(&id))
    };
    oracle.rows.jobs.values().any(|job| {
        let is_ahead = job.queue == record.queue && job.position < record.position;
        is_ahead && job.state == State::Queued && is_named(job.id)
    })
}

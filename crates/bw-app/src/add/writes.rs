//! The writes one add commits: each job with its log entries, the resource
//! of a chosen name, its sealed context, and its add key.

use bw_core::ids::ResourceId;
use bw_core::job::State;
use bw_core::log::LogEvent;
use bw_core::ports::JobRecord;
use bw_core::ports::{ClockPort, ResourceRecord, StateWrite};

use super::Extras;
use crate::{fresh, history, jobs, log};

/// The writes that store one new job: its row, and its log entries, the
/// pause too when it begins paused.
fn job_writes(record: &JobRecord) -> impl Iterator<Item = StateWrite> {
    let added = log::note(record.id, record.created_at, LogEvent::Added);
    let paused = match record.state {
        State::Paused { reason, .. } => Some(log::note(
            record.id,
            record.created_at,
            LogEvent::Paused { reason },
        )),
        _ => None,
    };
    jobs::stored(record, &[]).into_iter().chain([added]).chain(paused)
}

/// The writes that store new `records`: each with its log entry, the
/// resource of a chosen name, and its sealed context.
pub(super) fn new_writes(records: &[JobRecord], extras: &Extras, clock: &dyn ClockPort) -> Vec<StateWrite> {
    let mut writes: Vec<StateWrite> = records.iter().flat_map(job_writes).collect();
    let chosen = records.iter().filter(|record| extras.named.contains(&record.id));
    writes.extend(chosen.map(|record| {
        StateWrite::PutResource(ResourceRecord {
            id: fresh::id(clock, ResourceId::from_parts),
            job: record.id,
            name: record.name.clone(),
            size: None,
            validator: None,
        })
    }));
    let sealed = records
        .iter()
        .filter_map(|record| extras.sealed.get(&record.id).map(|sealed| (record.id, sealed)));
    writes.extend(sealed.map(|(job, sealed)| StateWrite::PutRequestContext {
        job,
        sealed: sealed.clone(),
    }));
    let keyed = records
        .iter()
        .filter_map(|record| Some((record.id, extras.keys.get(&record.id)?)));
    writes.extend(keyed.map(|(job, keyed)| StateWrite::PutAddKey {
        job,
        key: keyed.key.clone(),
        fingerprint: keyed.fingerprint,
    }));
    writes.push(history::started());
    writes
}

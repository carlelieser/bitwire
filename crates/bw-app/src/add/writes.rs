//! The writes that store the jobs an add makes.

use bw_core::ids::{JobId, ResourceId};
use bw_core::log::LogEvent;
use bw_core::ports::{ClockPort, JobRecord, ResourceRecord, StateWrite};

use super::Extras;
use crate::{fresh, history, jobs, log};

/// The writes that store new `records`: each with its log entry, the
/// resource of a chosen name, and its sealed context.
pub(super) fn new_writes(records: &[JobRecord], extras: &Extras, clock: &dyn ClockPort) -> Vec<StateWrite> {
    let mut writes: Vec<StateWrite> = records
        .iter()
        .flat_map(|record| {
            let added = log::note(record.id, record.created_at, LogEvent::Added);
            jobs::stored(record, &[]).into_iter().chain([added])
        })
        .collect();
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
    writes.extend(
        records
            .iter()
            .flat_map(|record| torrent_writes(record.id, extras)),
    );
    writes.push(history::started());
    writes
}

/// The writes that store what a new torrent job keeps beside its row.
fn torrent_writes(job: JobId, extras: &Extras) -> Vec<StateWrite> {
    let Some(row) = extras.torrents.get(&job) else {
        return Vec::new();
    };
    let torrent = StateWrite::PutTorrent {
        job,
        torrent: Box::new(row.record.clone()),
    };
    let progress = row
        .progress
        .clone()
        .map(|progress| StateWrite::PutTorrentProgress {
            job,
            progress: Box::new(progress),
        });
    std::iter::once(torrent).chain(progress).collect()
}

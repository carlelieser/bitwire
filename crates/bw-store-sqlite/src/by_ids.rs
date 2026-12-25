//! Reads of many jobs named by id: their rows, and what the store keeps
//! beside them, each in one transaction.

use std::collections::HashMap;

use bw_core::ids::JobId;
use bw_core::ports::{JobBelongings, JobRecord};
use rusqlite::{Connection, params_from_iter};

use crate::checksums::{self, COLUMNS};
use crate::codec::{Column, corrupt};
use crate::jobs::{JOB_COLUMNS, job_from_row};
use crate::{log, queries, responses, torrents};

/// Ids per statement, well under SQLite's least limit on variables (999).
const CHUNK: usize = 500;

/// The jobs of `ids` that exist, with their checksums, in the order of `ids`.
pub fn jobs(connection: &mut Connection, ids: &[JobId]) -> rusqlite::Result<Vec<JobRecord>> {
    let transaction = connection.transaction()?;
    let mut found = HashMap::with_capacity(ids.len());
    for chunk in ids.chunks(CHUNK) {
        let sql = format!(
            "SELECT {JOB_COLUMNS} FROM jobs WHERE id IN ({})",
            marks(chunk.len())
        );
        let mut statement = transaction.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(texts(chunk)), job_from_row)?;
        let rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut checksums = checksums_of(&transaction, chunk)?;
        for mut job in rows {
            job.checksums = checksums.remove(&job.id).unwrap_or_default();
            found.insert(job.id, job);
        }
    }
    transaction.finish()?;
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

/// What the store keeps beside the row of each job of `ids` that exists,
/// in the order of `ids`.
pub fn belongings(connection: &mut Connection, ids: &[JobId]) -> rusqlite::Result<Vec<JobBelongings>> {
    let existing: Vec<JobId> = jobs(connection, ids)?.into_iter().map(|job| job.id).collect();
    let transaction = connection.transaction()?;
    let mut kept = Vec::with_capacity(existing.len());
    for job in existing {
        kept.push(belongings_of(&transaction, job)?);
    }
    transaction.finish()?;
    Ok(kept)
}

fn belongings_of(connection: &Connection, job: JobId) -> rusqlite::Result<JobBelongings> {
    let resources = queries::resources(connection, job)?;
    let mut segment_maps = Vec::new();
    for resource in &resources {
        if let Some(map) = queries::segment_map(connection, resource.id)? {
            segment_maps.push((resource.id, map));
        }
    }
    Ok(JobBelongings {
        job,
        resources,
        segment_maps,
        request_context: queries::request_context(connection, job)?,
        last_response: responses::get(connection, job)?,
        torrent: torrents::get(connection, job)?,
        torrent_progress: torrents::get_progress(connection, job)?,
        log: log::of_job(connection, job, None)?.entries,
    })
}

fn checksums_of(
    connection: &Connection,
    chunk: &[JobId],
) -> rusqlite::Result<HashMap<JobId, Vec<bw_core::checksum::Checksum>>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM checksums WHERE job_id IN ({}) ORDER BY job_id, position",
        marks(chunk.len())
    );
    let mut statement = connection.prepare_cached(&sql)?;
    let mut rows = statement.query(params_from_iter(texts(chunk)))?;
    let mut grouped: HashMap<JobId, Vec<_>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let job: String = row.get(0)?;
        let job = job
            .parse()
            .map_err(|_| corrupt(Column::new("checksums", "job_id", 0), None, "it is not a job id"))?;
        grouped
            .entry(job)
            .or_default()
            .push(checksums::checksum_from_row(row, 0)?);
    }
    Ok(grouped)
}

fn marks(count: usize) -> String {
    vec!["?"; count].join(", ")
}

fn texts(ids: &[JobId]) -> impl Iterator<Item = String> + '_ {
    ids.iter().map(ToString::to_string)
}

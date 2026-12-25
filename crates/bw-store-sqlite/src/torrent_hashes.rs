//! The info hashes of torrent jobs' inputs, kept beside their rows so the
//! jobs that share a hash are found by an index (schema v22).

use std::collections::HashMap;

use bw_core::ids::JobId;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::torrent::{InfoHashes, Magnet};
use rusqlite::{Connection, Transaction, params};

use crate::checksums;
use crate::jobs::{JOB_COLUMNS, job_from_row};

/// Indexes the hashes `job`'s input names, in place of those it had.
pub fn put(transaction: &Transaction<'_>, job: &JobRecord) -> rusqlite::Result<()> {
    let id = job.id.to_string();
    transaction
        .prepare_cached("DELETE FROM torrent_hashes WHERE job_id = ?1")?
        .execute([&id])?;
    let mut insert =
        transaction.prepare_cached("INSERT INTO torrent_hashes (hash, job_id) VALUES (?1, ?2)")?;
    for hash in keys(&job.input) {
        insert.execute(params![hash, id])?;
    }
    Ok(())
}

/// The jobs whose input shares a hash with one of `hashes`, by position,
/// then id, with their checksums.
pub fn sharing(connection: &mut Connection, hashes: &[InfoHashes]) -> rusqlite::Result<Vec<JobRecord>> {
    let sql = format!(
        "SELECT {JOB_COLUMNS} FROM jobs WHERE id IN (SELECT job_id FROM torrent_hashes WHERE hash = ?1)"
    );
    let mut found: HashMap<JobId, JobRecord> = HashMap::new();
    {
        let mut statement = connection.prepare_cached(&sql)?;
        for key in hashes.iter().flat_map(keys_of) {
            for job in statement.query_map([key], job_from_row)? {
                let job = job?;
                found.insert(job.id, job);
            }
        }
    }
    let mut found: Vec<JobRecord> = found.into_values().collect();
    found.sort_by_key(|job| (job.position, job.id));
    found
        .into_iter()
        .map(|job| {
            let checksums = checksums::of_job(connection, job.id)?;
            Ok(JobRecord { checksums, ..job })
        })
        .collect()
}

/// The keys of the hashes a magnet link input names; none for another input.
fn keys(input: &Locator) -> Vec<String> {
    let Locator::Magnet(magnet) = input else {
        return Vec::new();
    };
    Magnet::parse(magnet.as_str())
        .map(|magnet| keys_of(&magnet.info_hashes))
        .unwrap_or_default()
}

fn keys_of(hashes: &InfoHashes) -> Vec<String> {
    let v1 = hashes.v1_hex().map(|hex| format!("v1:{hex}"));
    let v2 = hashes.v2_hex().map(|hex| format!("v2:{hex}"));
    v1.into_iter().chain(v2).collect()
}

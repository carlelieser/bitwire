use bw_core::ids::{JobId, ResourceId};
use bw_core::ports::{Checkpoint, HostProfile, QueueRecord, ResourceRecord, SealedContext, StateWrite};
use bw_core::time::Timestamp;
use bw_core::validator::Validator;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{
    Column, corrupt, decode_profile, decode_queue_policy, decode_validator, encode_profile,
    encode_queue_policy, encode_validator, from_sql_int, parsed, to_sql_int,
};
use crate::{checksums, jobs, log, responses, scrub_mark, search_index, torrents, wal};

/// Applies `writes` in one transaction and returns what became of its
/// checkpoint. One that deletes a sealed request context, alone, with its
/// job, or to put another in its place, or a private download's row
/// (FEATURES F-7.3), also marks the scrub owed in that transaction and
/// then empties the WAL, whose older frames still hold it. The mark stays
/// for the engine's scrub, as a backup may still hold the context, and a
/// checkpoint that cannot finish fails no commit (#570, #607).
pub fn commit(connection: &mut Connection, writes: Vec<StateWrite>) -> rusqlite::Result<Checkpoint> {
    commit_then(connection, writes, wal::truncate_wal)
}

/// As [`commit`], emptying the WAL with `checkpoint`.
pub fn commit_then(
    connection: &mut Connection,
    writes: Vec<StateWrite>,
    checkpoint: impl FnOnce(&Connection) -> rusqlite::Result<()>,
) -> rusqlite::Result<Checkpoint> {
    let transaction = connection.transaction()?;
    let erased = apply_all(&transaction, writes)?;
    if erased > 0 {
        scrub_mark::set(&transaction)?;
    }
    transaction.commit()?;
    if erased == 0 {
        return Ok(Checkpoint::NotNeeded);
    }
    Ok(wal::outcome(checkpoint(connection)))
}

/// Applies `writes`; how many sealed contexts and private rows they erased.
/// The search words of a private row are merged out of the index too.
fn apply_all(transaction: &Transaction<'_>, writes: Vec<StateWrite>) -> rusqlite::Result<usize> {
    let (mut erased, mut private) = (0, 0);
    for write in writes {
        if let StateWrite::DeleteJob(id)
        | StateWrite::DeleteRequestContext(id)
        | StateWrite::PutRequestContext { job: id, .. } = &write
        {
            erased += delete_request_context(transaction, *id)?;
        }
        private += match write {
            StateWrite::DeleteJob(id) => jobs::delete(transaction, id)?,
            write => apply(transaction, write).map(|()| 0)?,
        };
    }
    if private > 0 {
        search_index::merge(transaction)?;
    }
    Ok(erased + private)
}

fn apply(transaction: &Transaction<'_>, write: StateWrite) -> rusqlite::Result<()> {
    match write {
        StateWrite::PutQueue(queue) => put_queue(transaction, &queue),
        StateWrite::DeleteQueue(id) => {
            transaction.execute("DELETE FROM queues WHERE id = ?1", [id.to_string()])
        }
        StateWrite::PutJob(job) => jobs::put(transaction, &job),
        StateWrite::PutChecksums { job, checksums } => {
            checksums::put(transaction, job, &checksums).map(|()| checksums.len())
        }
        // Any row before it was deleted in `commit`, which counts it to
        // empty the WAL.
        StateWrite::PutRequestContext { job, sealed } => put_request_context(transaction, job, &sealed),
        // Deleted in `commit`, which counts it to empty the WAL.
        StateWrite::DeleteRequestContext(_) => Ok(0),
        StateWrite::PutLastResponse { job, response } => responses::put(transaction, job, &response),
        StateWrite::DeleteLastResponse(job) => responses::delete(transaction, job),
        StateWrite::DeleteJob(id) => jobs::delete(transaction, id),
        StateWrite::AppendLog { job, entry } => log::append(transaction, job, &entry).map(|()| 1),
        StateWrite::PutLog { job, entries } => log::put(transaction, job, &entries).map(|()| entries.len()),
        torrent @ (StateWrite::PutTorrent { .. }
        | StateWrite::PutTorrentProgress { .. }
        | StateWrite::PutTorrentPriorities { .. }) => apply_torrent(transaction, torrent),
        StateWrite::PutResource(resource) => put_resource(transaction, &resource),
        StateWrite::PutSegmentMap { resource, map } => put_segment_map(transaction, resource, &map),
        StateWrite::PutSetting { key, value } => put_setting(transaction, &key, &value),
        StateWrite::DeleteSetting(key) => {
            transaction.execute("DELETE FROM settings WHERE key = ?1", params![key])
        }
        StateWrite::PutAddKey {
            job,
            key,
            fingerprint,
        } => crate::add_keys::put(transaction, job, &key, fingerprint),
        removal @ (StateWrite::PutRemovalWork(_)
        | StateWrite::SetRemovalFile { .. }
        | StateWrite::DeleteRemovalWork(_)
        | StateWrite::RefuseRemovalWork(_)) => apply_removal(transaction, removal),
        StateWrite::PutHostProfile { host, profile } => put_host_profile(transaction, &host, &profile),
    }
    .map(|_| ())
}

/// A write of a torrent job's own rows.
fn apply_torrent(transaction: &Transaction<'_>, write: StateWrite) -> rusqlite::Result<usize> {
    match write {
        StateWrite::PutTorrent { job, torrent } => torrents::put(transaction, job, &torrent),
        StateWrite::PutTorrentProgress { job, progress } => {
            torrents::put_progress(transaction, job, &progress)
        }
        StateWrite::PutTorrentPriorities { job, priorities } => {
            torrents::put_priorities(transaction, job, &priorities)
        }
        _ => unreachable!("not a torrent write"),
    }
}

/// A write of the file work removals owe.
fn apply_removal(transaction: &Transaction<'_>, write: StateWrite) -> rusqlite::Result<usize> {
    match write {
        StateWrite::PutRemovalWork(row) => crate::removal_work::put(transaction, &row),
        StateWrite::SetRemovalFile { job, ordinal, state } => {
            crate::removal_files::set(transaction, job, ordinal, &state)
        }
        StateWrite::DeleteRemovalWork(job) => crate::removal_work::delete(transaction, job),
        StateWrite::RefuseRemovalWork(job) => crate::removal_work::refuse(transaction, job),
        _ => unreachable!("not a removal write"),
    }
}

fn put_host_profile(
    transaction: &Transaction<'_>,
    host: &str,
    profile: &HostProfile,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO host_profiles (host, profile, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (host) DO UPDATE SET profile = excluded.profile, updated_at = excluded.updated_at",
        params![host, encode_profile(profile), profile.updated_at.0],
    )
}

fn put_segment_map(
    transaction: &Transaction<'_>,
    resource: ResourceId,
    map: &[u8],
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO segment_maps (resource_id, map) VALUES (?1, ?2)
         ON CONFLICT (resource_id) DO UPDATE SET map = excluded.map",
        params![resource.to_string(), map],
    )
}

fn put_setting(transaction: &Transaction<'_>, key: &str, value: &str) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
}

fn put_queue(transaction: &Transaction<'_>, queue: &QueueRecord) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO queues (id, name, max_active, policy, position) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, max_active = excluded.max_active,
         policy = excluded.policy, position = excluded.position",
        params![
            queue.id.to_string(),
            queue.name,
            queue.max_active,
            encode_queue_policy(queue)?,
            queue.position
        ],
    )
}

fn put_request_context(
    transaction: &Transaction<'_>,
    job: JobId,
    sealed: &SealedContext,
) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO request_ctx (job_id, nonce, ciphertext) VALUES (?1, ?2, ?3)",
        params![job.to_string(), sealed.nonce, sealed.ciphertext],
    )
}

fn delete_request_context(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<usize> {
    transaction.execute("DELETE FROM request_ctx WHERE job_id = ?1", [job.to_string()])
}

fn put_resource(transaction: &Transaction<'_>, resource: &ResourceRecord) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO resources (id, job_id, name, size, validator) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (id) DO UPDATE SET job_id = excluded.job_id, name = excluded.name,
             size = excluded.size, validator = excluded.validator",
        params![
            resource.id.to_string(),
            resource.job.to_string(),
            resource.name,
            resource.size.map(to_sql_int),
            resource.validator.as_ref().map(encode_validator),
        ],
    )
}

fn optional_validator(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Validator>> {
    let Some(text) = row.get::<_, Option<String>>(column)? else {
        return Ok(None);
    };
    decode_validator(&text).map(Some).ok_or_else(|| {
        corrupt(
            Column::new("resources", "validator", column),
            None,
            "it is not a validator",
        )
    })
}

pub fn queues(connection: &mut Connection) -> rusqlite::Result<Vec<QueueRecord>> {
    let mut statement = connection
        .prepare("SELECT id, name, max_active, policy, position FROM queues ORDER BY position, id")?;
    let rows = statement.query_map([], |row| {
        let policy: String = row.get(3)?;
        let policy = decode_queue_policy(&policy)?;
        Ok(QueueRecord {
            id: parsed(row, Column::new("queues", "id", 0), |text| text.parse().ok())?,
            name: row.get(1)?,
            max_active: row.get(2)?,
            directory: policy.directory,
            is_paused: policy.is_paused,
            position: row.get(4)?,
            download_limit: policy.download_limit,
        })
    })?;
    rows.collect()
}

pub fn resources(connection: &Connection, job: JobId) -> rusqlite::Result<Vec<ResourceRecord>> {
    let mut statement = connection
        .prepare("SELECT id, job_id, name, size, validator FROM resources WHERE job_id = ?1 ORDER BY id")?;
    let rows = statement.query_map([job.to_string()], |row| {
        Ok(ResourceRecord {
            id: parsed(row, Column::new("resources", "id", 0), |text| text.parse().ok())?,
            job: parsed(row, Column::new("resources", "job_id", 1), |text| {
                text.parse().ok()
            })?,
            name: row.get(2)?,
            size: row.get::<_, Option<i64>>(3)?.map(from_sql_int),
            validator: optional_validator(row, 4)?,
        })
    })?;
    rows.collect()
}

pub fn segment_map(connection: &Connection, resource: ResourceId) -> rusqlite::Result<Option<Vec<u8>>> {
    connection
        .query_row(
            "SELECT map FROM segment_maps WHERE resource_id = ?1",
            [resource.to_string()],
            |row| row.get(0),
        )
        .optional()
}

pub fn request_context(connection: &Connection, job: JobId) -> rusqlite::Result<Option<SealedContext>> {
    connection
        .query_row(
            "SELECT nonce, ciphertext FROM request_ctx WHERE job_id = ?1",
            [job.to_string()],
            |row| {
                Ok(SealedContext {
                    nonce: row.get(0)?,
                    ciphertext: row.get(1)?,
                })
            },
        )
        .optional()
}

pub fn setting(connection: &mut Connection, key: &str) -> rusqlite::Result<Option<String>> {
    connection
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()
}

pub fn host_profile(connection: &mut Connection, host: &str) -> rusqlite::Result<Option<HostProfile>> {
    connection
        .query_row(
            "SELECT profile, updated_at FROM host_profiles WHERE host = ?1",
            [host],
            |row| decode_profile(&row.get::<_, String>(0)?, Timestamp(row.get(1)?)),
        )
        .optional()
}

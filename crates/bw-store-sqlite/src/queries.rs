use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::ports::{DiskFull, HostProfile, JobRecord, QueueRecord, ResourceRecord, StateWrite};
use bw_core::time::Timestamp;
use bw_core::validator::Validator;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::checksums;
use crate::codec::{
    corrupt, decode_directory, decode_profile, decode_queue_policy, decode_state, decode_validator,
    encode_locator, encode_options, encode_profile, encode_queue_policy, encode_state, encode_validator,
    from_sql_int, to_sql_int,
};

pub fn commit(connection: &mut Connection, writes: Vec<StateWrite>) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    for write in writes {
        apply(&transaction, write)?;
    }
    transaction.commit()
}

fn apply(transaction: &Transaction<'_>, write: StateWrite) -> rusqlite::Result<()> {
    match write {
        StateWrite::PutQueue(queue) => transaction.execute(
            "INSERT INTO queues (id, name, max_active, policy, position) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, max_active = excluded.max_active,
             policy = excluded.policy, position = excluded.position",
            params![
                queue.id.to_string(),
                queue.name,
                queue.max_active,
                encode_queue_policy(&queue),
                queue.position
            ],
        ),
        StateWrite::DeleteQueue(id) => transaction.execute("DELETE FROM queues WHERE id = ?1", [id.to_string()]),
        StateWrite::PutJob(job) => put_job(transaction, &job).and_then(|_| checksums::put(transaction, &job).map(|()| 1)),
        StateWrite::DeleteJob(id) => transaction.execute("DELETE FROM jobs WHERE id = ?1", [id.to_string()]),
        StateWrite::PutResource(resource) => put_resource(transaction, &resource),
        StateWrite::PutSegmentMap { resource, map } => transaction.execute(
            "INSERT INTO segment_maps (resource_id, map) VALUES (?1, ?2)
             ON CONFLICT (resource_id) DO UPDATE SET map = excluded.map",
            params![resource.to_string(), map],
        ),
        StateWrite::PutSetting { key, value } => transaction.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        ),
        StateWrite::DeleteSetting(key) => transaction.execute("DELETE FROM settings WHERE key = ?1", params![key]),
        StateWrite::PutHostProfile { host, profile } => transaction.execute(
            "INSERT INTO host_profiles (host, profile, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (host) DO UPDATE SET profile = excluded.profile, updated_at = excluded.updated_at",
            params![host, encode_profile(&profile), profile.updated_at.0],
        ),
    }
    .map(|_| ())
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

fn put_job(transaction: &Transaction<'_>, job: &JobRecord) -> rusqlite::Result<usize> {
    transaction.execute(
        "INSERT INTO jobs (id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)
         ON CONFLICT (id) DO UPDATE SET
             queue_id = excluded.queue_id, name = excluded.name, input = excluded.input,
             state = excluded.state, total_bytes = excluded.total_bytes,
             completed_bytes = excluded.completed_bytes, created_at = excluded.created_at,
             completed_at = excluded.completed_at, options = excluded.options, position = excluded.position,
             error_message = excluded.error_message, mime = excluded.mime, has_ranges = excluded.has_ranges,
             started_at = excluded.started_at, elapsed_seconds = excluded.elapsed_seconds,
             disk_full_volume = excluded.disk_full_volume, disk_full_needed = excluded.disk_full_needed,
             retry_at = excluded.retry_at",
        params![
            job.id.to_string(),
            job.queue.to_string(),
            job.name,
            encode_locator(&job.input),
            encode_state(job.state),
            job.total_bytes.map(to_sql_int),
            to_sql_int(job.completed_bytes),
            job.created_at.0,
            job.completed_at.map(|at| at.0),
            encode_options(job.directory.as_deref()),
            job.position,
            job.error_message,
            job.mime,
            job.has_ranges,
            job.started_at.map(|at| at.0),
            to_sql_int(job.elapsed_seconds),
            job.disk_full.as_ref().map(|full| &full.volume),
            job.disk_full
                .as_ref()
                .and_then(|full| full.needed_bytes)
                .map(to_sql_int),
            job.retry_at.map(|at| at.0),
        ],
    )
}

/// Parses a text column with `parse`, reporting what failed to decode.
fn parsed<T>(
    row: &Row<'_>,
    column: usize,
    what: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    parse(&text).ok_or_else(|| corrupt(column, what, &text))
}

fn optional_validator(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Validator>> {
    let Some(text) = row.get::<_, Option<String>>(column)? else {
        return Ok(None);
    };
    decode_validator(&text)
        .map(Some)
        .ok_or_else(|| corrupt(column, "validator", &text))
}

const JOB_COLUMNS: &str = "id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at";

fn job_from_row(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    Ok(JobRecord {
        id: parsed(row, 0, "job id", |text| text.parse().ok())?,
        queue: parsed(row, 1, "queue id", |text| text.parse().ok())?,
        name: row.get(2)?,
        input: parsed(row, 3, "locator", |text| Locator::parse(text).ok())?,
        state: parsed(row, 4, "state", decode_state)?,
        error_message: row.get(11)?,
        disk_full: disk_full(row)?,
        directory: parsed(row, 9, "job options", decode_directory)?,
        total_bytes: row.get::<_, Option<i64>>(5)?.map(from_sql_int),
        completed_bytes: from_sql_int(row.get(6)?),
        mime: row.get(12)?,
        has_ranges: row.get(13)?,
        created_at: Timestamp(row.get(7)?),
        completed_at: row.get::<_, Option<i64>>(8)?.map(Timestamp),
        started_at: row.get::<_, Option<i64>>(14)?.map(Timestamp),
        elapsed_seconds: from_sql_int(row.get(15)?),
        retry_at: row.get::<_, Option<i64>>(18)?.map(Timestamp),
        position: row.get(10)?,
        checksums: Vec::new(),
    })
}

fn disk_full(row: &Row<'_>) -> rusqlite::Result<Option<DiskFull>> {
    let volume: Option<String> = row.get(16)?;
    let needed: Option<i64> = row.get(17)?;
    Ok(volume.map(|volume| DiskFull {
        volume,
        needed_bytes: needed.map(from_sql_int),
    }))
}

pub fn queues(connection: &mut Connection) -> rusqlite::Result<Vec<QueueRecord>> {
    let mut statement = connection
        .prepare("SELECT id, name, max_active, policy, position FROM queues ORDER BY position, id")?;
    let rows = statement.query_map([], |row| {
        let policy: String = row.get(3)?;
        let (directory, is_paused) = decode_queue_policy(&policy)?;
        Ok(QueueRecord {
            id: parsed(row, 0, "queue id", |text| text.parse().ok())?,
            name: row.get(1)?,
            max_active: row.get(2)?,
            directory,
            is_paused,
            position: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn job(connection: &mut Connection, id: JobId) -> rusqlite::Result<Option<JobRecord>> {
    let sql = format!("SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1");
    let job = connection
        .query_row(&sql, [id.to_string()], job_from_row)
        .optional()?;
    job.map(|job| {
        let checksums = checksums::of_job(connection, id)?;
        Ok(JobRecord { checksums, ..job })
    })
    .transpose()
}

pub fn jobs(connection: &mut Connection, queue: Option<QueueId>) -> rusqlite::Result<Vec<JobRecord>> {
    let sql =
        format!("SELECT {JOB_COLUMNS} FROM jobs WHERE ?1 IS NULL OR queue_id = ?1 ORDER BY position, id");
    let mut checksums = checksums::by_job(connection)?;
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map([queue.map(|queue| queue.to_string())], job_from_row)?;
    rows.map(|row| {
        let job = row?;
        let checksums = checksums.remove(&job.id.to_string()).unwrap_or_default();
        Ok(JobRecord { checksums, ..job })
    })
    .collect()
}

pub fn resources(connection: &mut Connection, job: JobId) -> rusqlite::Result<Vec<ResourceRecord>> {
    let mut statement = connection
        .prepare("SELECT id, job_id, name, size, validator FROM resources WHERE job_id = ?1 ORDER BY id")?;
    let rows = statement.query_map([job.to_string()], |row| {
        Ok(ResourceRecord {
            id: parsed(row, 0, "resource id", |text| text.parse().ok())?,
            job: parsed(row, 1, "job id", |text| text.parse().ok())?,
            name: row.get(2)?,
            size: row.get::<_, Option<i64>>(3)?.map(from_sql_int),
            validator: optional_validator(row, 4)?,
        })
    })?;
    rows.collect()
}

pub fn segment_map(connection: &mut Connection, resource: ResourceId) -> rusqlite::Result<Option<Vec<u8>>> {
    connection
        .query_row(
            "SELECT map FROM segment_maps WHERE resource_id = ?1",
            [resource.to_string()],
            |row| row.get(0),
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

/// Every word of `query` must prefix a word of the job's name or URL.
pub fn search(connection: &mut Connection, query: &str) -> rusqlite::Result<Vec<JobId>> {
    let terms: Vec<String> = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{}\"*", word.to_lowercase()))
        .collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut statement = connection.prepare(
        "SELECT jobs.id FROM jobs_fts JOIN jobs ON jobs.rowid = jobs_fts.rowid
         WHERE jobs_fts MATCH ?1 ORDER BY jobs.created_at DESC, jobs.id DESC",
    )?;
    let rows = statement.query_map([terms.join(" ")], |row| {
        parsed(row, 0, "job id", |text| text.parse().ok())
    })?;
    rows.collect()
}

/// Merges the search index so deleted words leave it, rebuilds the file
/// without free pages, and empties the write-ahead log.
pub fn purge(connection: &mut Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "INSERT INTO jobs_fts (jobs_fts) VALUES ('optimize');
         VACUUM;
         PRAGMA wal_checkpoint(TRUNCATE);",
    )
}

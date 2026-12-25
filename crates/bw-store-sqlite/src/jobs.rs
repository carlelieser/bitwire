//! Job rows: writing one, and reading jobs back with their checksums.

use std::collections::HashSet;

use bw_core::bounded::{Label, Message};
use bw_core::category::Categories;
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{AuthChallenge, DiskFull, FailureDetail, JobRecord};
use bw_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{
    corrupt, decode_conflict, decode_cut, decode_directory, decode_download_limit, decode_file_replaced,
    decode_folder_kept, decode_max_connections, decode_state, encode_locator, encode_options, encode_state,
    from_sql_int, parsed, to_sql_int,
};
use crate::{checksums, swarm_options};

const PUT_JOB: &str = "INSERT INTO jobs (id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at, mismatch_restarts, ignores_content_digest, has_seen_content_digest, error_detail, context_revision, category, is_category_chosen, is_folder_by_category, error_challenge, completion_seq, ages_from, ageing_at, private_download)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32)
     ON CONFLICT (id) DO UPDATE SET
         queue_id = excluded.queue_id, name = excluded.name, input = excluded.input,
         state = excluded.state, total_bytes = excluded.total_bytes,
         completed_bytes = excluded.completed_bytes, created_at = excluded.created_at,
         completed_at = excluded.completed_at, options = bw_kept_options(jobs.options, excluded.options),
         position = excluded.position,
         error_message = excluded.error_message, mime = excluded.mime, has_ranges = excluded.has_ranges,
         started_at = excluded.started_at, elapsed_seconds = excluded.elapsed_seconds,
         disk_full_volume = excluded.disk_full_volume, disk_full_needed = excluded.disk_full_needed,
         retry_at = excluded.retry_at, mismatch_restarts = excluded.mismatch_restarts,
         ignores_content_digest = excluded.ignores_content_digest,
         has_seen_content_digest = excluded.has_seen_content_digest,
         error_detail = excluded.error_detail, context_revision = excluded.context_revision,
         category = excluded.category, is_category_chosen = excluded.is_category_chosen,
         is_folder_by_category = excluded.is_folder_by_category,
         error_challenge = excluded.error_challenge,
         completion_seq = excluded.completion_seq, ages_from = excluded.ages_from,
         ageing_at = excluded.ageing_at";

/// A write of a job whose indexed columns, and the columns triggers
/// watch, hold what is stored: it sets only the others, so a checkpoint
/// rewrites no index and fires no trigger. Its parameters are `PUT_JOB`'s
/// but the last: whether a job is private is the insert's alone, so no
/// later write changes it.
const PUT_UNINDEXED: &str = "UPDATE jobs SET
         completed_bytes = ?7, completed_at = ?9, options = bw_kept_options(options, ?10),
         error_message = ?12, mime = ?13,
         has_ranges = ?14, started_at = ?15, elapsed_seconds = ?16, disk_full_volume = ?17,
         disk_full_needed = ?18, retry_at = ?19, mismatch_restarts = ?20, has_seen_content_digest = ?22,
         error_detail = ?23, context_revision = ?24, is_category_chosen = ?26,
         is_folder_by_category = ?27, error_challenge = ?28, ageing_at = ?31
     WHERE id = ?1 AND queue_id IS ?2 AND name IS ?3 AND input IS ?4 AND state IS ?5
         AND total_bytes IS ?6 AND created_at IS ?8 AND position IS ?11
         AND ignores_content_digest IS ?21 AND category IS ?25
         AND completion_seq IS ?29 AND ages_from IS ?30";

/// Writes `job`: only its unindexed columns when no indexed one changed,
/// as at a checkpoint, else the whole row.
pub fn put(transaction: &Transaction<'_>, job: &JobRecord) -> rusqlite::Result<usize> {
    let updated = put_with(transaction, PUT_UNINDEXED, job)?;
    if updated > 0 {
        return Ok(updated);
    }
    let written = put_with(transaction, PUT_JOB, job)?;
    crate::torrent_hashes::put(transaction, job)?;
    Ok(written)
}

/// Runs `sql` with as many of `job`'s columns as it takes, numbered as in
/// `PUT_JOB`.
fn put_with(transaction: &Transaction<'_>, sql: &str, job: &JobRecord) -> rusqlite::Result<usize> {
    let mut statement = transaction.prepare_cached(sql)?;
    let columns = params![
        job.id.to_string(),
        job.queue.to_string(),
        job.name,
        encode_locator(&job.input),
        encode_state(job.state),
        job.total_bytes.map(to_sql_int),
        to_sql_int(job.completed_bytes),
        job.created_at.0,
        job.completed_at.map(|at| at.0),
        encode_options(job),
        job.position,
        job.error_message.as_deref(),
        job.mime.as_deref(),
        job.has_ranges,
        job.started_at.map(|at| at.0),
        to_sql_int(job.elapsed_seconds),
        job.disk_full.as_ref().map(|full| full.volume.as_str()),
        needed_bytes(job),
        job.retry_at.map(|at| at.0),
        job.mismatch_restarts,
        job.ignores_content_digest,
        job.has_seen_content_digest,
        job.error_detail.map(FailureDetail::name),
        job.context_revision,
        job.category,
        job.is_category_chosen,
        job.is_folder_by_category,
        job.error_challenge.as_ref().map(encode_challenge),
        job.completion.map(to_sql_int),
        job.ages_from.map(|at| at.0),
        job.ageing_at.map(|at| at.0),
        job.is_private_download,
    ];
    let count = statement.parameter_count();
    statement.execute(&columns[..count])
}

pub const JOB_COLUMNS: &str = "id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at, mismatch_restarts, ignores_content_digest, has_seen_content_digest, error_detail, context_revision, category, is_category_chosen, is_folder_by_category, error_challenge, completion_seq, ages_from, ageing_at, private_download";

/// The job a row holds, its texts marked cut as its options record.
pub fn job_from_row(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let mut job = stored_job(row)?;
    job.mark_cut(&parsed(row, 9, "job options", decode_cut)?);
    Ok(job)
}

/// The job a row holds, each text within its bound: a row stored before
/// the bounds may hold one past them.
#[expect(
    clippy::too_many_lines,
    reason = "one line per field: the record has more fields than the limit has lines"
)]
fn stored_job(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    Ok(JobRecord {
        id: parsed(row, 0, "job id", |text| text.parse().ok())?,
        queue: parsed(row, 1, "queue id", |text| text.parse().ok())?,
        name: row.get(2)?,
        input: parsed(row, 3, "locator", |text| Locator::parse(text).ok())?,
        state: parsed(row, 4, "state", decode_state)?,
        error_message: row.get::<_, Option<String>>(11)?.map(Message::cut),
        error_detail: error_detail(row)?,
        error_challenge: error_challenge(row)?,
        disk_full: disk_full(row)?,
        directory: parsed(row, 9, "job options", decode_directory)?,
        total_bytes: row.get::<_, Option<i64>>(5)?.map(from_sql_int),
        completed_bytes: from_sql_int(row.get(6)?),
        mime: row.get::<_, Option<String>>(12)?.map(Label::cut),
        has_ranges: row.get(13)?,
        created_at: Timestamp(row.get(7)?),
        completed_at: row.get::<_, Option<i64>>(8)?.map(Timestamp),
        completion: row.get::<_, Option<i64>>(28)?.map(from_sql_int),
        ages_from: row.get::<_, Option<i64>>(29)?.map(Timestamp),
        ageing_at: row.get::<_, Option<i64>>(30)?.map(Timestamp),
        started_at: row.get::<_, Option<i64>>(14)?.map(Timestamp),
        elapsed_seconds: from_sql_int(row.get(15)?),
        retry_at: row.get::<_, Option<i64>>(18)?.map(Timestamp),
        position: row.get(10)?,
        checksums: Vec::new(),
        mismatch_restarts: row.get(19)?,
        max_connections: parsed(row, 9, "job options", decode_max_connections)?,
        download_limit: parsed(row, 9, "job options", decode_download_limit)?,
        ignores_content_digest: row.get(20)?,
        has_seen_content_digest: row.get(21)?,
        is_file_replaced: parsed(row, 9, "job options", decode_file_replaced)?,
        // Any value but 0 reads as private, so a damaged row fails closed.
        is_private_download: row.get::<_, i64>(31)? != 0,
        conflict: parsed(row, 9, "job options", decode_conflict)?,
        context_revision: row.get(23)?,
        category: category(row)?,
        is_category_chosen: row.get(25)?,
        is_folder_by_category: row.get(26)?,
        folder_kept: parsed(row, 9, "job options", decode_folder_kept)?,
        seeding: parsed(row, 9, "job options", swarm_options::decode_seeding)?,
        swarm: parsed(row, 9, "job options", swarm_options::decode_swarm)?,
    })
}

/// The stored category; a row a migration left without one reads as the
/// built-in rules sort it, as the fill at open would.
fn category(row: &Row<'_>) -> rusqlite::Result<String> {
    if let Some(category) = row.get(24)? {
        return Ok(category);
    }
    let (name, mime): (String, Option<String>) = (row.get(2)?, row.get(12)?);
    Ok(Categories::default().assign(&name, mime.as_deref()).to_owned())
}

fn error_detail(row: &Row<'_>) -> rusqlite::Result<Option<FailureDetail>> {
    let name: Option<String> = row.get(22)?;
    name.map(|name| FailureDetail::from_name(&name).ok_or_else(|| corrupt(22, "failure detail", &name)))
        .transpose()
}

fn encode_challenge(challenge: &AuthChallenge) -> String {
    serde_json::to_string(challenge).expect("a challenge serializes")
}

fn error_challenge(row: &Row<'_>) -> rusqlite::Result<Option<AuthChallenge>> {
    let text: Option<String> = row.get(27)?;
    text.map(|text| serde_json::from_str(&text).map_err(|_| corrupt(27, "sign-in challenge", &text)))
        .transpose()
}

/// What a job stopped for a full disk needs, as stored.
fn needed_bytes(job: &JobRecord) -> Option<i64> {
    let full = job.disk_full.as_ref()?;
    full.needed_bytes.map(to_sql_int)
}

fn disk_full(row: &Row<'_>) -> rusqlite::Result<Option<DiskFull>> {
    let volume: Option<String> = row.get(16)?;
    let needed: Option<i64> = row.get(17)?;
    Ok(volume.map(|volume| DiskFull {
        volume: Label::cut(volume),
        needed_bytes: needed.map(from_sql_int),
    }))
}

pub fn job(connection: &Connection, id: JobId) -> rusqlite::Result<Option<JobRecord>> {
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

/// The statement that reads the jobs that have one input, by the input index.
pub fn input_lookup() -> String {
    format!("SELECT {JOB_COLUMNS} FROM jobs WHERE input = ?1")
}

/// The jobs whose input is one of `inputs`, by position, then id, each
/// read by the input index, with its checksums.
pub fn with_inputs(connection: &mut Connection, inputs: &[Locator]) -> rusqlite::Result<Vec<JobRecord>> {
    let distinct: HashSet<String> = inputs.iter().map(encode_locator).collect();
    let mut found = Vec::new();
    {
        let mut statement = connection.prepare_cached(&input_lookup())?;
        for text in &distinct {
            let rows = statement.query_map([text], job_from_row)?;
            found.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
    }
    found.sort_by_key(|job| (job.position, job.id));
    found
        .into_iter()
        .map(|job| {
            let checksums = checksums::of_job(connection, job.id)?;
            Ok(JobRecord { checksums, ..job })
        })
        .collect()
}

/// Gives each job stored before categories its category by the built-in
/// rules, which were the only ones then.
pub fn categorize_unsorted(connection: &mut Connection) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    let unsorted: Vec<(String, String, Option<String>)> = {
        let mut statement =
            transaction.prepare_cached("SELECT id, name, mime FROM jobs WHERE category IS NULL")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let categories = Categories::default();
    {
        let mut update = transaction.prepare_cached("UPDATE jobs SET category = ?1 WHERE id = ?2")?;
        for (id, name, mime) in unsorted {
            update.execute(params![categories.assign(&name, mime.as_deref()), id])?;
        }
    }
    transaction.commit()
}

/// Deletes the job and every row keyed by it; 1 when it was a private
/// download.
pub fn delete(transaction: &Transaction<'_>, id: JobId) -> rusqlite::Result<usize> {
    let mut statement =
        transaction.prepare_cached("DELETE FROM jobs WHERE id = ?1 RETURNING private_download")?;
    let markers = statement.query_map([id.to_string()], |row| row.get::<_, i64>(0))?;
    markers
        .map(|marker| marker.map(|value| usize::from(value != 0)))
        .sum()
}

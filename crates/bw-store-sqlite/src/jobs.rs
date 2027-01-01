use std::collections::HashSet;

use bw_core::bounded::{Label, Message};
use bw_core::category::Categories;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AuthChallenge, FailureDetail, JobContent, JobRecord};
use rusqlite::{Connection, OptionalExtension, ToSql, Transaction, params};

use crate::checksums;
use crate::codec::{encode_locator, encode_options, encode_state, to_sql_int};

mod row;

pub use self::row::{JOB_COLUMNS, job_from_row};

const PUT_JOB: &str = "INSERT INTO jobs (id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at, mismatch_restarts, ignores_content_digest, has_seen_content_digest, error_detail, context_revision, category, is_category_chosen, is_folder_by_category, error_challenge, completion_seq, ages_from, ageing_at, retry_error_kind, disk_full_data_folder, private_download, error_http_status)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35)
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
         ageing_at = excluded.ageing_at, retry_error_kind = excluded.retry_error_kind,
         disk_full_data_folder = excluded.disk_full_data_folder,
          error_http_status = excluded.error_http_status";

/// Sets only columns no index or trigger watches, so a checkpoint rewrites
/// no index and fires no trigger. Whether a job is private is the insert's
/// alone, so no later write changes it.
const PUT_UNINDEXED: &str = "UPDATE jobs SET
         completed_bytes = ?7, completed_at = ?9, options = bw_kept_options(options, ?10),
         error_message = ?12, mime = ?13,
         has_ranges = ?14, started_at = ?15, elapsed_seconds = ?16, disk_full_volume = ?17,
         disk_full_needed = ?18, retry_at = ?19, mismatch_restarts = ?20, has_seen_content_digest = ?22,
         error_detail = ?23, context_revision = ?24, is_category_chosen = ?26,
         is_folder_by_category = ?27, error_challenge = ?28, ageing_at = ?31,
         retry_error_kind = ?32, disk_full_data_folder = ?33, error_http_status = ?35
     WHERE id = ?1 AND queue_id IS ?2 AND name IS ?3 AND input IS ?4 AND state IS ?5
         AND total_bytes IS ?6 AND created_at IS ?8 AND position IS ?11
         AND ignores_content_digest IS ?21 AND category IS ?25
         AND completion_seq IS ?29 AND ages_from IS ?30";

pub fn put(transaction: &Transaction<'_>, job: &JobRecord) -> rusqlite::Result<usize> {
    let updated = put_with(transaction, PUT_UNINDEXED, job)?;
    if updated > 0 {
        return Ok(updated);
    }
    let written = put_with(transaction, PUT_JOB, job)?;
    crate::torrent_hashes::put(transaction, job)?;
    Ok(written)
}

fn put_with(transaction: &Transaction<'_>, sql: &str, job: &JobRecord) -> rusqlite::Result<usize> {
    let columns = params![
        job.id.to_string(),
        job.queue.to_string(),
        job.source.name,
        encode_locator(&job.source.input)?,
        encode_state(job.status.state),
        job.content.total_bytes.map(to_sql_int),
        to_sql_int(job.content.completed_bytes),
        job.status.created_at.0,
        job.status.completed_at.map(|at| at.0),
        encode_options(job)?,
        job.scheduling.position,
        job.failure_message().map(Message::as_str),
        job.content.mime.as_deref(),
        job.content.has_ranges,
        job.status.started_at.map(|at| at.0),
        to_sql_int(job.status.elapsed_seconds),
        disk_full_volume(job),
        needed_bytes(job),
        job.scheduling.retry_at.map(|at| at.0),
        job.content.mismatch_restarts,
        job.content.ignores_content_digest,
        job.content.has_seen_content_digest,
        job.failure_detail().map(FailureDetail::name),
        job.source.context_revision,
        job.placement.category,
        job.placement.is_category_chosen,
        job.placement.is_folder_by_category,
        job.failure_challenge().map(encode_challenge),
        job.retention.completion.map(to_sql_int),
        job.retention.ages_from.map(|at| at.0),
        job.retention.ageing_at.map(|at| at.0),
        job.retry_kind().map(JobErrorKind::name),
        job.errors
            .disk_full
            .as_ref()
            .is_some_and(|full| full.is_data_folder),
        job.placement.is_private_download,
        job.failure_http_status(),
    ];
    written(transaction, sql, columns)
}

/// A statement binds as many of a job's columns as it takes, so the UPDATE
/// that leaves the insert's own columns alone binds a prefix of the same list.
fn written(transaction: &Transaction<'_>, sql: &str, columns: &[&dyn ToSql]) -> rusqlite::Result<usize> {
    let mut statement = transaction.prepare_cached(sql)?;
    let count = statement.parameter_count();
    let taken = columns
        .get(..count)
        .ok_or(rusqlite::Error::InvalidParameterCount(count, columns.len()))?;
    statement.execute(taken)
}

fn disk_full_volume(job: &JobRecord) -> Option<&str> {
    job.errors
        .disk_full
        .as_ref()
        .and_then(|full| full.volume.as_ref())
        .map(Label::as_str)
}

fn encode_challenge(challenge: &AuthChallenge) -> String {
    serde_json::to_string(challenge).expect("a challenge serializes")
}

fn needed_bytes(job: &JobRecord) -> Option<i64> {
    let full = job.errors.disk_full.as_ref()?;
    full.needed_bytes.map(to_sql_int)
}

pub fn job(connection: &Connection, id: JobId) -> rusqlite::Result<Option<JobRecord>> {
    let sql = format!("SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1");
    let job = connection
        .query_row(&sql, [id.to_string()], job_from_row)
        .optional()?;
    job.map(|job| {
        let checksums = checksums::of_job(connection, id)?;
        Ok(JobRecord {
            content: JobContent {
                checksums: checksums,
                ..job.clone().content
            },
            ..job
        })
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
        Ok(JobRecord {
            content: JobContent {
                checksums: checksums,
                ..job.clone().content
            },
            ..job
        })
    })
    .collect()
}

pub fn input_lookup() -> String {
    format!("SELECT {JOB_COLUMNS} FROM jobs WHERE input = ?1")
}

pub fn with_inputs(connection: &mut Connection, inputs: &[Locator]) -> rusqlite::Result<Vec<JobRecord>> {
    let distinct: HashSet<String> = inputs
        .iter()
        .map(encode_locator)
        .collect::<rusqlite::Result<_>>()?;
    let mut found = Vec::new();
    {
        let mut statement = connection.prepare_cached(&input_lookup())?;
        for text in &distinct {
            let rows = statement.query_map([text], job_from_row)?;
            found.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
    }
    found.sort_by_key(|job| (job.scheduling.position, job.id));
    found
        .into_iter()
        .map(|job| {
            let checksums = checksums::of_job(connection, job.id)?;
            Ok(JobRecord {
                content: JobContent {
                    checksums: checksums,
                    ..job.clone().content
                },
                ..job
            })
        })
        .collect()
}

/// The built-in rules were the only ones before categories were stored.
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

/// 1 when it was a private download.
pub fn delete(transaction: &Transaction<'_>, id: JobId) -> rusqlite::Result<usize> {
    let mut statement =
        transaction.prepare_cached("DELETE FROM jobs WHERE id = ?1 RETURNING private_download")?;
    let markers = statement.query_map([id.to_string()], |row| row.get::<_, i64>(0))?;
    markers
        .map(|marker| marker.map(|value| usize::from(value != 0)))
        .sum()
}

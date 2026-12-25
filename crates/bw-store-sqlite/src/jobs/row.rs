//! A job's row as read: each column decoded, and one that does not decode
//! named by its column and the job (A-76).

use bw_core::bounded::{Label, Message};
use bw_core::category::Categories;
use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{AuthChallenge, DiskFull, FailureDetail, JobRecord, RecordedFailure};
use bw_core::time::Timestamp;
use rusqlite::Row;

use crate::codec::{
    Column, corrupt, decode_conflict, decode_cut, decode_directory, decode_download_limit,
    decode_file_replaced, decode_folder_kept, decode_max_connections, decode_state, from_sql_int, parsed,
};
use crate::swarm_options;

pub const JOB_COLUMNS: &str = "id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at, mismatch_restarts, ignores_content_digest, has_seen_content_digest, error_detail, context_revision, category, is_category_chosen, is_folder_by_category, error_challenge, completion_seq, ages_from, ageing_at, retry_error_kind, disk_full_data_folder, private_download";

const ID: Column = Column::new("jobs", "id", 0);
const QUEUE: Column = Column::new("jobs", "queue_id", 1);
const INPUT: Column = Column::new("jobs", "input", 3);
const STATE: Column = Column::new("jobs", "state", 4);
const OPTIONS: Column = Column::new("jobs", "options", 9);

/// The job whose row this is, when its id reads.
fn row_job(row: &Row<'_>) -> Option<JobId> {
    parsed(row, ID, |text| text.parse().ok()).ok()
}

/// `column` of this job's row as `parse` reads it; one that does not
/// parse names the job, where its id reads (A-76).
fn job_parsed<T>(
    row: &Row<'_>,
    column: Column,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column.index)?;
    parse(&text).ok_or_else(|| corrupt(column, row_job(row), "it does not parse"))
}

/// The job a row holds, its texts marked cut as its options record.
pub fn job_from_row(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let mut job = stored_job(row)?;
    job.mark_cut(&job_parsed(row, OPTIONS, decode_cut)?);
    Ok(job)
}

/// The job a row holds, each text within its bound: a row stored before
/// the bounds may hold one past them. Its state and progress are read
/// here, over the rest of the row as [`stored_choices`] reads it.
fn stored_job(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let base = stored_choices(row)?;
    Ok(JobRecord {
        name: row.get(2)?,
        state: job_parsed(row, STATE, decode_state)?,
        failure: failure(row)?,
        disk_full: disk_full(row)?,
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
        mismatch_restarts: row.get(19)?,
        ..base
    })
}

/// The row's job, its options, and the flags it keeps, over a queued
/// record of its id, queue, and input; its checksums are read apart.
fn stored_choices(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let id = parsed(row, ID, |text| text.parse().ok())?;
    let queue = job_parsed(row, QUEUE, |text| text.parse().ok())?;
    let input = job_parsed(row, INPUT, |text| Locator::parse(text).ok())?;
    Ok(JobRecord {
        directory: job_parsed(row, OPTIONS, decode_directory)?,
        max_connections: job_parsed(row, OPTIONS, decode_max_connections)?,
        download_limit: job_parsed(row, OPTIONS, decode_download_limit)?,
        ignores_content_digest: row.get(20)?,
        has_seen_content_digest: row.get(21)?,
        is_file_replaced: job_parsed(row, OPTIONS, decode_file_replaced)?,
        // Any value but 0 reads as private, so a damaged row fails closed.
        is_private_download: row.get::<_, i64>(33)? != 0,
        conflict: job_parsed(row, OPTIONS, decode_conflict)?,
        context_revision: row.get(23)?,
        category: category(row)?,
        is_category_chosen: row.get(25)?,
        is_folder_by_category: row.get(26)?,
        folder_kept: job_parsed(row, OPTIONS, decode_folder_kept)?,
        seeding: job_parsed(row, OPTIONS, swarm_options::decode_seeding)?,
        swarm: job_parsed(row, OPTIONS, swarm_options::decode_swarm)?,
        ..JobRecord::queued(id, queue, input)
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

/// The recorded failure, present exactly when `error_message` is: the other
/// failure columns travel with it, so a stray one alone reads as none.
fn failure(row: &Row<'_>) -> rusqlite::Result<Option<RecordedFailure>> {
    let Some(message) = row.get::<_, Option<String>>(11)? else {
        return Ok(None);
    };
    Ok(Some(RecordedFailure {
        message: Message::cut(message),
        detail: error_detail(row)?,
        challenge: error_challenge(row)?,
        retry_kind: retry_error_kind(row)?,
    }))
}

fn retry_error_kind(row: &Row<'_>) -> rusqlite::Result<Option<JobErrorKind>> {
    let name: Option<String> = row.get(31)?;
    name.map(|name| {
        JobErrorKind::from_name(&name).ok_or_else(|| {
            corrupt(
                Column::new("jobs", "retry_error_kind", 31),
                row_job(row),
                "it names no job error kind",
            )
        })
    })
    .transpose()
}

fn error_detail(row: &Row<'_>) -> rusqlite::Result<Option<FailureDetail>> {
    let name: Option<String> = row.get(22)?;
    name.map(|name| {
        FailureDetail::from_name(&name).ok_or_else(|| {
            corrupt(
                Column::new("jobs", "error_detail", 22),
                row_job(row),
                "it names no failure detail",
            )
        })
    })
    .transpose()
}

fn error_challenge(row: &Row<'_>) -> rusqlite::Result<Option<AuthChallenge>> {
    let text: Option<String> = row.get(27)?;
    text.map(|text| {
        serde_json::from_str(&text).map_err(|_| {
            corrupt(
                Column::new("jobs", "error_challenge", 27),
                row_job(row),
                "it is not a sign-in challenge",
            )
        })
    })
    .transpose()
}

fn disk_full(row: &Row<'_>) -> rusqlite::Result<Option<DiskFull>> {
    let volume = row.get::<_, Option<String>>(16)?.map(Label::cut);
    let needed: Option<i64> = row.get(17)?;
    if row.get::<_, bool>(32)? {
        return Ok(Some(DiskFull::data_folder(volume)));
    }
    Ok(volume.map(|volume| DiskFull::on(volume, needed.map(from_sql_int))))
}

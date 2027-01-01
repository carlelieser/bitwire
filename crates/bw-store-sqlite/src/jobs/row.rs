use bw_core::bounded::{Label, Message};
use bw_core::category::Categories;
use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::locator::Locator;
use bw_core::ports::{
    AuthChallenge, DiskFull, FailureDetail, JobContent, JobErrors, JobLimits, JobPlacement, JobRecord,
    JobRetention, JobScheduling, JobSource, JobStatus, JobTorrent, RecordedFailure,
};
use bw_core::time::Timestamp;
use rusqlite::Row;

use crate::codec::{
    Column, corrupt, decode_conflict, decode_cut, decode_directory, decode_download_limit,
    decode_file_replaced, decode_folder_kept, decode_max_connections, decode_state, from_sql_int, parsed,
};
use crate::swarm_options;

pub const JOB_COLUMNS: &str = "id, queue_id, name, input, state, total_bytes, completed_bytes, created_at, completed_at, options, position, error_message, mime, has_ranges, started_at, elapsed_seconds, disk_full_volume, disk_full_needed, retry_at, mismatch_restarts, ignores_content_digest, has_seen_content_digest, error_detail, context_revision, category, is_category_chosen, is_folder_by_category, error_challenge, completion_seq, ages_from, ageing_at, retry_error_kind, disk_full_data_folder, private_download, error_http_status";

const ID: Column = Column::new("jobs", "id", 0);
const QUEUE: Column = Column::new("jobs", "queue_id", 1);
const INPUT: Column = Column::new("jobs", "input", 3);
const STATE: Column = Column::new("jobs", "state", 4);
const OPTIONS: Column = Column::new("jobs", "options", 9);

fn row_job(row: &Row<'_>) -> Option<JobId> {
    parsed(row, ID, |text| text.parse().ok()).ok()
}

fn job_parsed<T>(
    row: &Row<'_>,
    column: Column,
    parse: impl FnOnce(&str) -> Option<T>,
) -> rusqlite::Result<T> {
    let text: String = row.get(column.index)?;
    parse(&text).ok_or_else(|| corrupt(column, row_job(row), "it does not parse"))
}

pub fn job_from_row(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let mut job = stored_job(row)?;
    job.mark_cut(&job_parsed(row, OPTIONS, decode_cut)?);
    Ok(job)
}

/// A row stored before the bounds may hold a text past them.
fn stored_job(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let JobRecord {
        id,
        queue,
        source,
        placement,
        limits,
        torrent,
        content: base_content,
        ..
    } = stored_choices(row)?;
    Ok(JobRecord {
        id,
        queue,
        source: JobSource {
            input: source.input,
            name: row.get(2)?,
            context_revision: source.context_revision,
        },
        status: JobStatus {
            state: job_parsed(row, STATE, decode_state)?,
            created_at: Timestamp(row.get(7)?),
            started_at: row.get::<_, Option<i64>>(14)?.map(Timestamp),
            completed_at: row.get::<_, Option<i64>>(8)?.map(Timestamp),
            elapsed_seconds: from_sql_int(row.get(15)?),
        },
        scheduling: JobScheduling {
            retry_at: row.get::<_, Option<i64>>(18)?.map(Timestamp),
            position: row.get(10)?,
        },
        retention: JobRetention {
            completion: row.get::<_, Option<i64>>(28)?.map(from_sql_int),
            ages_from: row.get::<_, Option<i64>>(29)?.map(Timestamp),
            ageing_at: row.get::<_, Option<i64>>(30)?.map(Timestamp),
        },
        errors: JobErrors {
            failure: failure(row)?,
            disk_full: disk_full(row)?,
        },
        content: JobContent {
            total_bytes: row.get::<_, Option<i64>>(5)?.map(from_sql_int),
            completed_bytes: from_sql_int(row.get(6)?),
            mime: row.get::<_, Option<String>>(12)?.map(Label::cut),
            has_ranges: row.get(13)?,
            checksums: Vec::new(),
            mismatch_restarts: row.get(19)?,
            ignores_content_digest: base_content.ignores_content_digest,
            has_seen_content_digest: base_content.has_seen_content_digest,
        },
        placement,
        limits,
        torrent,
    })
}

fn stored_choices(row: &Row<'_>) -> rusqlite::Result<JobRecord> {
    let id = parsed(row, ID, |text| text.parse().ok())?;
    let queue = job_parsed(row, QUEUE, |text| text.parse().ok())?;
    let input = job_parsed(row, INPUT, |text| Locator::parse(text).ok())?;
    Ok(JobRecord {
        limits: JobLimits {
            max_connections: job_parsed(row, OPTIONS, decode_max_connections)?,
            download_limit: job_parsed(row, OPTIONS, decode_download_limit)?,
        },
        torrent: JobTorrent {
            seeding: job_parsed(row, OPTIONS, swarm_options::decode_seeding)?,
            swarm: job_parsed(row, OPTIONS, swarm_options::decode_swarm)?,
        },
        placement: JobPlacement {
            directory: job_parsed(row, OPTIONS, decode_directory)?,
            category: category(row)?,
            is_category_chosen: row.get(25)?,
            is_folder_by_category: row.get(26)?,
            folder_kept: job_parsed(row, OPTIONS, decode_folder_kept)?,
            is_file_replaced: job_parsed(row, OPTIONS, decode_file_replaced)?,
            // Any value but 0 reads as private, so a damaged row fails closed.
            is_private_download: row.get::<_, i64>(33)? != 0,
            conflict: job_parsed(row, OPTIONS, decode_conflict)?,
        },
        content: JobContent {
            total_bytes: None,
            completed_bytes: 0,
            mime: None,
            has_ranges: None,
            checksums: Vec::new(),
            mismatch_restarts: 0,
            ignores_content_digest: row.get(20)?,
            has_seen_content_digest: row.get(21)?,
        },
        source: JobSource {
            input,
            name: String::new(),
            context_revision: row.get(23)?,
        },
        ..JobRecord::queued(id, queue, Locator::File(std::path::PathBuf::new()))
    })
}

/// A row a migration left without one reads as the built-in rules sort it,
/// as the fill at open would.
fn category(row: &Row<'_>) -> rusqlite::Result<String> {
    if let Some(category) = row.get(24)? {
        return Ok(category);
    }
    let (name, mime): (String, Option<String>) = (row.get(2)?, row.get(12)?);
    Ok(Categories::default().assign(&name, mime.as_deref()).to_owned())
}

/// The other failure columns travel with `error_message`, so a stray one
/// alone reads as none.
fn failure(row: &Row<'_>) -> rusqlite::Result<Option<RecordedFailure>> {
    let Some(message) = row.get::<_, Option<String>>(11)? else {
        return Ok(None);
    };
    Ok(Some(RecordedFailure {
        message: Message::cut(message),
        detail: error_detail(row)?,
        challenge: error_challenge(row)?,
        retry_kind: retry_error_kind(row)?,
        http_status: error_http_status(row)?,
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

fn error_http_status(row: &Row<'_>) -> rusqlite::Result<Option<u16>> {
    let status: Option<i64> = row.get(34)?;
    status
        .map(|status| {
            u16::try_from(status).map_err(|_| {
                corrupt(
                    Column::new("jobs", "error_http_status", 34),
                    row_job(row),
                    "it is not an HTTP status",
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

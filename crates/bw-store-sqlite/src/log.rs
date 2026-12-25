//! Job log rows in `events`: the event as JSON in `data`, its kind beside
//! it. Every append and put-back trims the oldest rows past the bounds,
//! read from the counts the schema's triggers keep.

use bw_core::ids::JobId;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{Column, corrupt, from_sql_int, to_sql_int};
use crate::jobs;

/// The `event_counts` scope that counts every row.
const EVERY_ROW: &str = "*";

const OLDEST_OF_JOB: &str =
    "DELETE FROM events WHERE seq IN (SELECT seq FROM events WHERE job_id = ?1 ORDER BY seq LIMIT ?2)";
const OLDEST: &str = "DELETE FROM events WHERE seq IN (SELECT seq FROM events ORDER BY seq LIMIT ?1)";

/// Appends `entry`, or merges it into the job's newest entry when it
/// repeats it ([`LogEntry::merged`]); the merged entry takes a new `seq`.
pub fn append(transaction: &Transaction<'_>, job: JobId, entry: &LogEntry) -> rusqlite::Result<()> {
    let merged = if entry.can_merge() {
        merged_into_newest(transaction, job, entry)?
    } else {
        None
    };
    let entry = merged.as_ref().unwrap_or(entry);
    let (kind, data) = encoded(&entry.event)?;
    transaction.execute(
        "INSERT INTO events (at, kind, job_id, data) VALUES (?1, ?2, ?3, ?4)",
        params![entry.at.0, kind, job.to_string(), data],
    )?;
    trim(transaction, job)
}

/// `entry` taken into the job's newest entry, which goes, when it repeats it.
fn merged_into_newest(
    transaction: &Transaction<'_>,
    job: JobId,
    entry: &LogEntry,
) -> rusqlite::Result<Option<LogEntry>> {
    let newest = transaction
        .query_row(
            "SELECT seq, at, data FROM events WHERE job_id = ?1 ORDER BY seq DESC LIMIT 1",
            [job.to_string()],
            logged,
        )
        .optional()?;
    let Some(merged) = newest.as_ref().and_then(|newest| newest.entry.merged(entry)) else {
        return Ok(None);
    };
    let seq = newest.map_or(0, |newest| to_sql_int(newest.seq));
    transaction.execute("DELETE FROM events WHERE seq = ?1", [seq])?;
    Ok(Some(merged))
}

pub fn put(transaction: &Transaction<'_>, job: JobId, entries: &[LoggedEntry]) -> rusqlite::Result<()> {
    for logged in entries {
        let (kind, data) = encoded(&logged.entry.event)?;
        transaction.execute(
            "INSERT INTO events (seq, at, kind, job_id, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                to_sql_int(logged.seq),
                logged.entry.at.0,
                kind,
                job.to_string(),
                data
            ],
        )?;
    }
    trim(transaction, job)
}

/// The event's kind, and the event as JSON.
fn encoded(event: &LogEvent) -> rusqlite::Result<(String, String)> {
    let data = serde_json::to_value(event)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    let kind = data["kind"].as_str().unwrap_or_default().to_owned();
    Ok((kind, data.to_string()))
}

/// Deletes the job's oldest rows past [`ENTRIES_PER_JOB`], then the
/// store's oldest past [`ENTRIES_KEPT`].
fn trim(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<()> {
    let id = job.to_string();
    let of_job = excess(transaction, &id, ENTRIES_PER_JOB)?;
    if of_job > 0 {
        transaction.execute(OLDEST_OF_JOB, params![id, of_job])?;
    }
    let overall = excess(transaction, EVERY_ROW, ENTRIES_KEPT)?;
    if overall > 0 {
        transaction.execute(OLDEST, [overall])?;
    }
    Ok(())
}

/// How many rows `scope` has beyond `bound`.
fn excess(transaction: &Transaction<'_>, scope: &str, bound: u64) -> rusqlite::Result<i64> {
    let rows: Option<i64> = transaction
        .query_row("SELECT rows FROM event_counts WHERE scope = ?1", [scope], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(rows.unwrap_or(0) - to_sql_int(bound))
}

/// Counts the rows again, so a count that drifted from the table never
/// makes the bounds drop entries they should keep.
pub fn recount(connection: &mut Connection) -> rusqlite::Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute_batch(
        "DELETE FROM event_counts;
         INSERT INTO event_counts (scope, rows) SELECT '*', COUNT(*) FROM events HAVING COUNT(*) > 0;
         INSERT INTO event_counts (scope, rows)
             SELECT job_id, COUNT(*) FROM events WHERE job_id IS NOT NULL GROUP BY job_id;",
    )?;
    transaction.commit()
}

/// The job and its log in one read transaction.
pub fn with_job(
    connection: &mut Connection,
    id: JobId,
    after: Option<u64>,
) -> rusqlite::Result<Option<(JobRecord, JobLog)>> {
    let transaction = connection.transaction()?;
    let Some(job) = jobs::job(&transaction, id)? else {
        return Ok(None);
    };
    let log = of_job(&transaction, id, after)?;
    transaction.finish()?;
    Ok(Some((job, log)))
}

pub fn of_job(connection: &Connection, job: JobId, after: Option<u64>) -> rusqlite::Result<JobLog> {
    let id = job.to_string();
    let oldest: Option<String> = connection
        .query_row(
            "SELECT kind FROM events WHERE job_id = ?1 ORDER BY seq LIMIT 1",
            [&id],
            |row| row.get(0),
        )
        .optional()?;
    let mut statement =
        connection.prepare("SELECT seq, at, data FROM events WHERE job_id = ?1 AND seq > ?2 ORDER BY seq")?;
    let after = after.map_or(0, to_sql_int);
    let entries = statement
        .query_map(params![id, after], logged)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(JobLog {
        entries,
        has_earlier: oldest.is_none_or(|kind| kind != "added"),
    })
}

fn logged(row: &Row<'_>) -> rusqlite::Result<LoggedEntry> {
    let data: String = row.get(2)?;
    let event: LogEvent = serde_json::from_str(&data)
        .map_err(|_| corrupt(Column::new("events", "data", 2), None, "it is not a log event"))?;
    Ok(LoggedEntry {
        seq: from_sql_int(row.get(0)?),
        entry: LogEntry {
            at: Timestamp(row.get(1)?),
            event,
        },
    })
}

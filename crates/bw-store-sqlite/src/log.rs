//! Job log rows in `events`: the event as JSON in `data`, its kind beside
//! it, bounded on every append.

use bw_core::ids::JobId;
use bw_core::log::{ENTRIES_KEPT, ENTRIES_PER_JOB, JobLog, LogEntry, LogEvent, LoggedEntry};
use bw_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use crate::codec::{corrupt, from_sql_int, to_sql_int};

pub fn append(transaction: &Transaction<'_>, job: JobId, entry: &LogEntry) -> rusqlite::Result<()> {
    insert(transaction, job, None, entry)?;
    let seq = transaction.last_insert_rowid();
    transaction.execute(
        "DELETE FROM events WHERE job_id = ?1 AND seq <= (
             SELECT seq FROM events WHERE job_id = ?1 ORDER BY seq DESC LIMIT 1 OFFSET ?2)",
        params![job.to_string(), to_sql_int(ENTRIES_PER_JOB)],
    )?;
    transaction.execute(
        "DELETE FROM events WHERE seq <= ?1",
        [seq - to_sql_int(ENTRIES_KEPT)],
    )?;
    Ok(())
}

pub fn put(transaction: &Transaction<'_>, job: JobId, entries: &[LoggedEntry]) -> rusqlite::Result<()> {
    for logged in entries {
        insert(transaction, job, Some(logged.seq), &logged.entry)?;
    }
    Ok(())
}

fn insert(
    transaction: &Transaction<'_>,
    job: JobId,
    seq: Option<u64>,
    entry: &LogEntry,
) -> rusqlite::Result<usize> {
    let data = serde_json::to_value(&entry.event)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    let kind = data["kind"].as_str().unwrap_or_default().to_owned();
    transaction.execute(
        "INSERT INTO events (seq, at, kind, job_id, data) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            seq.map(to_sql_int),
            entry.at.0,
            kind,
            job.to_string(),
            data.to_string()
        ],
    )
}

pub fn of_job(connection: &mut Connection, job: JobId, after: Option<u64>) -> rusqlite::Result<JobLog> {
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
        has_earlier: oldest.is_some_and(|kind| kind != "added"),
    })
}

fn logged(row: &Row<'_>) -> rusqlite::Result<LoggedEntry> {
    let data: String = row.get(2)?;
    let event: LogEvent = serde_json::from_str(&data).map_err(|_| corrupt(2, "log event", &data))?;
    Ok(LoggedEntry {
        seq: from_sql_int(row.get(0)?),
        entry: LogEntry {
            at: Timestamp(row.get(1)?),
            event,
        },
    })
}

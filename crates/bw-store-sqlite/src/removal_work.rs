//! File work removals owe the jobs they took off the list, one row a job
//! (schema v23), with a torrent's files in rows of their own (schema v28).

use std::path::PathBuf;

use bw_core::ids::JobId;
use bw_core::ports::{FileWork, RemovalWork};
use rusqlite::{Connection, Row, Transaction, params};

use crate::codec::{Column, corrupt, path_text, to_sql_int};
use crate::removal_files;

pub fn put(transaction: &Transaction<'_>, row: &RemovalWork) -> rusqlite::Result<usize> {
    let (kind, path) = match &row.work {
        FileWork::Trash(path) => ("trash", path),
        FileWork::Discard(path) => ("discard", path),
        FileWork::Torrent { folder, files } => {
            removal_files::put(transaction, row.job, files)?;
            ("torrent", folder)
        }
    };
    transaction.execute(
        "INSERT INTO removal_work (job_id, kind, path) VALUES (?1, ?2, ?3)
         ON CONFLICT (job_id) DO UPDATE SET kind = excluded.kind, path = excluded.path, attempts = 0",
        params![row.job.to_string(), kind, path_text(path)?],
    )
}

pub fn delete(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<usize> {
    removal_files::delete(transaction, job)?;
    transaction.execute("DELETE FROM removal_work WHERE job_id = ?1", [job.to_string()])
}

/// Counts one more refusal of the job's row, if it has one.
pub fn refuse(transaction: &Transaction<'_>, job: JobId) -> rusqlite::Result<usize> {
    transaction.execute(
        "UPDATE removal_work SET attempts = attempts + 1 WHERE job_id = ?1",
        [job.to_string()],
    )
}

/// The first `limit` rows, those refused fewer times first, then by job id.
pub fn first(connection: &Connection, limit: usize) -> rusqlite::Result<Vec<RemovalWork>> {
    let mut statement = connection
        .prepare_cached("SELECT job_id, kind, path FROM removal_work ORDER BY attempts, job_id LIMIT ?1")?;
    let limit = to_sql_int(u64::try_from(limit).unwrap_or(u64::MAX));
    let rows = statement.query_map([limit], decode)?;
    let mut rows: Vec<RemovalWork> = rows.collect::<rusqlite::Result<_>>()?;
    for row in &mut rows {
        if let FileWork::Torrent { files, .. } = &mut row.work {
            *files = removal_files::of_job(connection, row.job)?;
        }
    }
    Ok(rows)
}

fn decode(row: &Row<'_>) -> rusqlite::Result<RemovalWork> {
    let (job, kind, path): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
    let job = job.parse().map_err(|_| {
        corrupt(
            Column::new("removal_work", "job_id", 0),
            None,
            "it is not a job id",
        )
    })?;
    let path = PathBuf::from(path);
    let work = match kind.as_str() {
        "trash" => FileWork::Trash(path),
        "discard" => FileWork::Discard(path),
        "torrent" => FileWork::Torrent {
            folder: path,
            files: Vec::new(),
        },
        _ => {
            return Err(corrupt(
                Column::new("removal_work", "kind", 1),
                Some(job),
                "it names no file work",
            ));
        }
    };
    Ok(RemovalWork { job, work })
}

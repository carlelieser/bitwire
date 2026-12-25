//! A job's checksum rows, written apart from the job's row. Scopes are
//! stored as `whole` or `<start>-<end>`.

use std::collections::HashMap;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ids::{JobId, ResourceId};
use bw_core::time::Timestamp;
use rusqlite::{Connection, Row, Transaction, params};

use crate::codec::{Column, corrupt, from_sql_int, to_sql_int};

pub const COLUMNS: &str = "job_id, algorithm, expected, actual, scope, origin, verified_at, resource_id";

/// Replaces the job's rows with `checksums`, in order.
pub fn put(transaction: &Transaction<'_>, job: JobId, checksums: &[Checksum]) -> rusqlite::Result<()> {
    let id = job.to_string();
    transaction.execute("DELETE FROM checksums WHERE job_id = ?1", [&id])?;
    for (position, checksum) in (0_i64..).zip(checksums) {
        transaction.execute(
            "INSERT INTO checksums (job_id, position, algorithm, expected, actual, scope, origin, verified_at, resource_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                position,
                checksum.algorithm.name(),
                checksum.expected.as_bytes(),
                checksum.actual.as_ref().map(Digest::as_bytes),
                encode_scope(&checksum.scope),
                checksum.origin.name(),
                checksum.verified_at.map(|at| at.0),
                checksum.resource.map(|resource| resource.to_string()),
            ],
        )?;
    }
    Ok(())
}

pub fn of_job(connection: &Connection, job: JobId) -> rusqlite::Result<Vec<Checksum>> {
    let sql = format!("SELECT {COLUMNS} FROM checksums WHERE job_id = ?1 ORDER BY position");
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map([job.to_string()], |row| checksum_from_row(row, 0))?;
    rows.collect()
}

/// Every job's checksums, by job.
pub fn by_job(connection: &Connection) -> rusqlite::Result<HashMap<String, Vec<Checksum>>> {
    let sql = format!("SELECT {COLUMNS} FROM checksums ORDER BY job_id, position");
    let mut statement = connection.prepare(&sql)?;
    let mut rows = statement.query([])?;
    let mut grouped: HashMap<String, Vec<Checksum>> = HashMap::new();
    while let Some(row) = rows.next()? {
        grouped
            .entry(row.get(0)?)
            .or_default()
            .push(checksum_from_row(row, 0)?);
    }
    Ok(grouped)
}

/// `COLUMNS` of the `checksums` table in a join.
pub fn joined_columns() -> String {
    let columns: Vec<String> = COLUMNS
        .split(", ")
        .map(|column| format!("checksums.{column}"))
        .collect();
    columns.join(", ")
}

/// The checksum in [`joined_columns`] from column `first` on; `None` for
/// a job a left join found none for.
pub fn joined(row: &Row<'_>, first: usize) -> rusqlite::Result<Option<Checksum>> {
    if row.get::<_, Option<String>>(first)?.is_none() {
        return Ok(None);
    }
    checksum_from_row(row, first).map(Some)
}

/// The checksum in `COLUMNS` from column `first` on.
pub fn checksum_from_row(row: &Row<'_>, first: usize) -> rusqlite::Result<Checksum> {
    let scope: String = row.get(first + 4)?;
    let origin: String = row.get(first + 5)?;
    Ok(Checksum {
        algorithm: Algorithm::from_name(&row.get::<_, String>(first + 1)?),
        expected: Digest::from_bytes(row.get(first + 2)?),
        actual: row.get::<_, Option<Vec<u8>>>(first + 3)?.map(Digest::from_bytes),
        scope: decode_scope(&scope).ok_or_else(|| {
            corrupt(
                Column::new("checksums", "scope", first + 4),
                None,
                "it names no scope",
            )
        })?,
        origin: ChecksumOrigin::from_name(&origin).ok_or_else(|| {
            corrupt(
                Column::new("checksums", "origin", first + 5),
                None,
                "it names no origin",
            )
        })?,
        verified_at: row.get::<_, Option<i64>>(first + 6)?.map(Timestamp),
        resource: resource(row, first + 7)?,
    })
}

fn resource(row: &Row<'_>, at: usize) -> rusqlite::Result<Option<ResourceId>> {
    let Some(text) = row.get::<_, Option<String>>(at)? else {
        return Ok(None);
    };
    text.parse().map(Some).map_err(|_| {
        corrupt(
            Column::new("checksums", "resource_id", at),
            None,
            "it is not a resource id",
        )
    })
}

fn encode_scope(scope: &ChecksumScope) -> String {
    match scope {
        ChecksumScope::WholeFile => "whole".to_owned(),
        ChecksumScope::Range(range) => format!("{}-{}", to_sql_int(range.start), to_sql_int(range.end)),
    }
}

fn decode_scope(text: &str) -> Option<ChecksumScope> {
    if text == "whole" {
        return Some(ChecksumScope::WholeFile);
    }
    let (start, end) = text.split_once('-')?;
    let bound = |text: &str| text.parse::<i64>().ok().map(from_sql_int);
    Some(ChecksumScope::Range(bound(start)?..bound(end)?))
}

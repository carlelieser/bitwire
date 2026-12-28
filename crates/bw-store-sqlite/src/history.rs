//! Each read names its partial index: the stored state's index matches
//! `state = 'complete'` too, and would read every complete job.

use bw_core::ports::{Ageing, HistoryCut, HistoryEntry};
use bw_core::time::Timestamp;
use rusqlite::{Connection, Row, params};

use crate::codec::{Column, from_sql_int, parsed};

/// A list and its count read the same rows.
macro_rules! aged_before {
    () => {
        "FROM jobs INDEXED BY jobs_complete_age WHERE state = 'complete' AND ages_from < ?1 AND completion_seq IS NOT NULL"
    };
}
macro_rules! beyond_newest {
    () => {
        "FROM jobs INDEXED BY jobs_complete_order WHERE state = 'complete' AND completion_seq <= (
             SELECT completion_seq FROM jobs INDEXED BY jobs_complete_order
             WHERE state = 'complete' AND completion_seq IS NOT NULL
             ORDER BY completion_seq DESC LIMIT 1 OFFSET ?1)"
    };
}
macro_rules! unaged {
    () => {
        "FROM jobs INDEXED BY jobs_complete_age WHERE state = 'complete' AND ages_from IS NULL AND completion_seq IS NOT NULL"
    };
}

pub const AGED_BEFORE: &str = concat!(
    "SELECT id, completion_seq, ages_from ",
    aged_before!(),
    " ORDER BY ages_from, id"
);

pub const BEYOND_NEWEST: &str = concat!(
    "SELECT id, completion_seq, ages_from ",
    beyond_newest!(),
    " ORDER BY completion_seq"
);

pub const UNAGED: &str = concat!("SELECT id, completion_seq, ages_from ", unaged!(), " ORDER BY id");

pub const START_AGEING: &str = concat!(
    "UPDATE jobs SET ages_from = MAX(?1, COALESCE(completed_at, ?1)), ageing_at = ?1 WHERE rowid IN (SELECT rowid ",
    unaged!(),
    " AND completion_seq <= ?3 LIMIT ?2)"
);

/// A scan, run only at a start that lost `history.highest`. Safe only
/// because `START_AGEING` writes `ageing_at` solely for rows with a
/// `completion_seq` set, so a complete job without one never gains one.
pub const LATEST_AGEING_START: &str = "SELECT MAX(ageing_at) FROM jobs WHERE state = 'complete'";

pub const COUNT_AGED_BEFORE: &str = concat!("SELECT COUNT(*) ", aged_before!());
pub const COUNT_BEYOND_NEWEST: &str = concat!("SELECT COUNT(*) ", beyond_newest!());
pub const COUNT_UNAGED: &str = concat!("SELECT COUNT(*) ", unaged!());

pub(crate) fn history(connection: &Connection, cut: HistoryCut) -> rusqlite::Result<Vec<HistoryEntry>> {
    let (sql, bound) = match cut {
        HistoryCut::AgedBefore(at) => (AGED_BEFORE, Some(at.0)),
        HistoryCut::BeyondNewest(count) => (BEYOND_NEWEST, Some(i64::from(count))),
        HistoryCut::Unaged => (UNAGED, None),
    };
    let mut statement = connection.prepare_cached(sql)?;
    match bound {
        Some(bound) => statement.query_map(params![bound], entry)?.collect(),
        None => statement.query_map([], entry)?.collect(),
    }
}

pub(crate) fn count(connection: &Connection, cut: HistoryCut) -> rusqlite::Result<u64> {
    let (sql, bound) = match cut {
        HistoryCut::AgedBefore(at) => (COUNT_AGED_BEFORE, Some(at.0)),
        HistoryCut::BeyondNewest(count) => (COUNT_BEYOND_NEWEST, Some(i64::from(count))),
        HistoryCut::Unaged => (COUNT_UNAGED, None),
    };
    let mut statement = connection.prepare_cached(sql)?;
    let counted: i64 = match bound {
        Some(bound) => statement.query_row(params![bound], |row| row.get(0))?,
        None => statement.query_row([], |row| row.get(0))?,
    };
    Ok(from_sql_int(counted))
}

pub(crate) fn highest_completion(connection: &Connection) -> rusqlite::Result<Option<u64>> {
    let highest: Option<i64> =
        connection.query_row("SELECT MAX(completion_seq) FROM jobs", [], |row| row.get(0))?;
    Ok(highest.map(from_sql_int))
}

pub(crate) fn latest_ageing_start(connection: &Connection) -> rusqlite::Result<Option<Timestamp>> {
    let latest: Option<i64> = connection.query_row(LATEST_AGEING_START, [], |row| row.get(0))?;
    Ok(latest.map(Timestamp))
}

pub(crate) fn start_ageing(connection: &Connection, ageing: Ageing, limit: u32) -> rusqlite::Result<u64> {
    let mut statement = connection.prepare_cached(START_AGEING)?;
    let through = i64::try_from(ageing.through).unwrap_or(i64::MAX);
    let started = statement.execute(params![ageing.at.0, i64::from(limit), through])?;
    Ok(u64::try_from(started).unwrap_or(u64::MAX))
}

fn entry(row: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        job: parsed(row, Column::new("jobs", "id", 0), |text| text.parse().ok())?,
        completion: from_sql_int(row.get(1)?),
        ages_from: row.get::<_, Option<i64>>(2)?.map(Timestamp),
    })
}

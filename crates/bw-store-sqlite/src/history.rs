//! What the retention pass reads of the history (FEATURES F-3.4): only the
//! id, completion order, and ageing start of `Complete` jobs, through the
//! partial indexes on their age and their order, so a pass reads no row
//! it keeps beyond those, and none of the rest of any row. Each read names
//! its index: the index of the stored state matches `state = 'complete'`
//! too, and would read every complete job.

use bw_core::ports::{Ageing, HistoryCut, HistoryEntry};
use bw_core::time::Timestamp;
use rusqlite::{Connection, Row, params};

use crate::codec::{Column, from_sql_int, parsed};

/// The rows of each cut: a list and its count read the same ones.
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

/// Complete jobs that started to age before `?1`, oldest first.
pub const AGED_BEFORE: &str = concat!(
    "SELECT id, completion_seq, ages_from ",
    aged_before!(),
    " ORDER BY ages_from, id"
);

/// Complete jobs beyond the newest `?1`, oldest first: those that
/// completed no later than the newest one past the count.
pub const BEYOND_NEWEST: &str = concat!(
    "SELECT id, completion_seq, ages_from ",
    beyond_newest!(),
    " ORDER BY completion_seq"
);

/// Complete jobs that have not started to age, by id.
pub const UNAGED: &str = concat!("SELECT id, completion_seq, ages_from ", unaged!(), " ORDER BY id");

/// Starts at most `?2` complete jobs not yet ageing and placed no later
/// than `?3` ageing at `?1`, or their completion time where that is later,
/// noting `?1` as the believed time their ageing started.
pub const START_AGEING: &str = concat!(
    "UPDATE jobs SET ages_from = MAX(?1, COALESCE(completed_at, ?1)), ageing_at = ?1 WHERE rowid IN (SELECT rowid ",
    unaged!(),
    " AND completion_seq <= ?3 LIMIT ?2)"
);

/// The latest believed time a complete job started to age at. A scan of
/// the complete jobs, run only at a start that lost `history.highest`.
pub const LATEST_AGEING_START: &str = "SELECT MAX(ageing_at) FROM jobs WHERE state = 'complete'";

/// How many rows each of the three reads.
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

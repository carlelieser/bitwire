//! What the retention pass reads of the history (FEATURES F-3.4): only the
//! id, completion order, and ageing start of `Complete` jobs, through the
//! partial indexes on their age and their order, so a pass reads no row
//! it keeps beyond those, and none of the rest of any row.

use bw_core::ports::{HistoryCut, HistoryEntry};
use bw_core::time::Timestamp;
use rusqlite::{Connection, Row, params};

use crate::codec::{from_sql_int, parsed};

/// Complete jobs that started to age before `?1`, oldest first.
pub const AGED_BEFORE: &str = "SELECT id, completion_seq, ages_from FROM jobs
     WHERE state = 'complete' AND ages_from < ?1 AND completion_seq IS NOT NULL
     ORDER BY ages_from, id";

/// Complete jobs beyond the newest `?1`, oldest first: those that
/// completed no later than the newest one past the count.
pub const BEYOND_NEWEST: &str = "SELECT id, completion_seq, ages_from FROM jobs
     WHERE state = 'complete' AND completion_seq <= (
         SELECT completion_seq FROM jobs
         WHERE state = 'complete' AND completion_seq IS NOT NULL
         ORDER BY completion_seq DESC LIMIT 1 OFFSET ?1)
     ORDER BY completion_seq";

/// Complete jobs that have not started to age, by id.
pub const UNAGED: &str = "SELECT id, completion_seq, ages_from FROM jobs
     WHERE state = 'complete' AND ages_from IS NULL AND completion_seq IS NOT NULL
     ORDER BY id";

/// The latest place a complete job holds, from the order's index alone.
pub const LAST_COMPLETION: &str = "SELECT MAX(completion_seq) FROM jobs WHERE state = 'complete'";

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

pub(crate) fn last_completion(connection: &Connection) -> rusqlite::Result<Option<u64>> {
    let last: Option<i64> = connection
        .prepare_cached(LAST_COMPLETION)?
        .query_row([], |row| row.get(0))?;
    Ok(last.map(from_sql_int))
}

fn entry(row: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        job: parsed(row, 0, "job id", |text| text.parse().ok())?,
        completion: from_sql_int(row.get(1)?),
        ages_from: row.get::<_, Option<i64>>(2)?.map(Timestamp),
    })
}

//! How many jobs there are in each place the sidebar counts, each read
//! from a covering index of its column alone, in one transaction.

use std::collections::BTreeMap;

use bw_core::job::JobState;
use bw_core::ports::JobCounts;
use rusqlite::{Connection, Row, Transaction};

use crate::codec::{Column, decode_state, from_sql_int, parsed};

pub const BY_STATE: &str = "SELECT state, count(*) FROM jobs GROUP BY state";
pub const BY_QUEUE: &str = "SELECT queue_id, count(*) FROM jobs GROUP BY queue_id";
pub const BY_CATEGORY: &str = "SELECT category, count(*) FROM jobs GROUP BY category";

pub fn job_counts(connection: &mut Connection) -> rusqlite::Result<JobCounts> {
    let transaction = connection.transaction()?;
    let stored = grouped(&transaction, BY_STATE, state)?;
    let queues = grouped(&transaction, BY_QUEUE, |row| {
        parsed(row, Column::new("jobs", "queue_id", 0), |text| text.parse().ok())
    })?;
    let categories = grouped(&transaction, BY_CATEGORY, |row| row.get(0))?;
    transaction.commit()?;
    let states = by_rank(stored);
    Ok(JobCounts {
        all: states.iter().map(|(_, count)| count).sum(),
        states,
        queues: queues.into_iter().collect(),
        categories: categories.into_iter().collect(),
    })
}

fn state(row: &Row<'_>) -> rusqlite::Result<JobState> {
    parsed(row, Column::new("jobs", "state", 0), |text| {
        decode_state(text).map(JobState::from)
    })
}

/// The stored states' counts joined by the state without its details, in
/// a job's life order.
fn by_rank(stored: Vec<(JobState, u64)>) -> Vec<(JobState, u64)> {
    let mut by_state: BTreeMap<u8, (JobState, u64)> = BTreeMap::new();
    for (state, count) in stored {
        by_state.entry(state.rank()).or_insert((state, 0)).1 += count;
    }
    by_state.into_values().collect()
}

/// Each group `sql` counts, by the key `key` reads from its first column.
fn grouped<K>(
    transaction: &Transaction<'_>,
    sql: &str,
    key: impl Fn(&Row<'_>) -> rusqlite::Result<K>,
) -> rusqlite::Result<Vec<(K, u64)>> {
    let mut statement = transaction.prepare_cached(sql)?;
    let rows = statement.query_map([], |row| Ok((key(row)?, from_sql_int(row.get(1)?))))?;
    rows.collect()
}

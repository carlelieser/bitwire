//! How many jobs there are in each place the sidebar counts, each read
//! from the index of its column alone, in one transaction.

use bw_core::job::JobState;
use bw_core::ports::JobCounts;
use rusqlite::{Connection, Row, Transaction};

use crate::codec::{corrupt, from_sql_int, parsed};

pub const BY_STATE: &str = "SELECT state_rank, count(*) FROM jobs GROUP BY state_rank";
pub const BY_QUEUE: &str = "SELECT queue_id, count(*) FROM jobs GROUP BY queue_id";
pub const BY_CATEGORY: &str = "SELECT category, count(*) FROM jobs GROUP BY category";

pub fn job_counts(connection: &mut Connection) -> rusqlite::Result<JobCounts> {
    let transaction = connection.transaction()?;
    let mut states = grouped(&transaction, BY_STATE, state)?;
    let queues = grouped(&transaction, BY_QUEUE, |row| {
        parsed(row, 0, "queue id", |text| text.parse().ok())
    })?;
    let categories = grouped(&transaction, BY_CATEGORY, |row| row.get(0))?;
    transaction.commit()?;
    states.sort_by_key(|(state, _)| state.rank());
    Ok(JobCounts {
        all: states.iter().map(|(_, count)| count).sum(),
        states,
        queues: queues.into_iter().collect(),
        categories: categories.into_iter().collect(),
    })
}

fn state(row: &Row<'_>) -> rusqlite::Result<JobState> {
    let rank: u8 = row.get(0)?;
    JobState::from_rank(rank).ok_or_else(|| corrupt(0, "state rank", &rank.to_string()))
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

//! Which index a page reads: the order's, testing the filters on each
//! job, or the filters' own, sorting what they keep.

use bw_core::ports::{JobMatch, JobOrder, SortBy};
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use super::{FEW_MATCHES, conditions};

/// Whether a page in `order` should walk the order's index, testing the
/// filters on each job, rather than read the filters' index and sort what
/// they keep: when they keep many jobs and no index of theirs holds them
/// in the order.
pub fn is_order_walked(
    connection: &Connection,
    filter: &JobMatch,
    order: JobOrder,
) -> rusqlite::Result<bool> {
    let plain = conditions(filter, None);
    if plain.clauses.is_empty() || is_held_in_order(filter, order) {
        return Ok(false);
    }
    let probe = format!("SELECT count(*) FROM (SELECT 1 FROM jobs{} LIMIT ?)", plain.sql());
    let mut statement = connection.prepare_cached(&probe)?;
    let values = plain
        .values
        .iter()
        .cloned()
        .chain([Value::Integer(FEW_MATCHES + 1)]);
    let count: i64 = statement.query_row(params_from_iter(values), |row| row.get(0))?;
    Ok(count > FEW_MATCHES)
}

/// Whether an index of the filters reads their jobs in `order`: one state
/// by id or time added, or a queue or a category by id.
fn is_held_in_order(filter: &JobMatch, order: JobOrder) -> bool {
    let is_one_state = filter.states.len() == 1 && matches!(order.by, SortBy::Id | SortBy::Added);
    let is_by_id = order.by == SortBy::Id;
    let is_one_group = filter.queue.is_some() || filter.category.is_some();
    is_one_state || (is_by_id && is_one_group)
}

pub fn has_many_matches(connection: &Connection, terms: &str) -> rusqlite::Result<bool> {
    let probe = "SELECT count(*) FROM (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?1 LIMIT ?2)";
    let mut statement = connection.prepare_cached(probe)?;
    let count: i64 = statement.query_row(params![terms, FEW_MATCHES + 1], |row| row.get(0))?;
    Ok(count > FEW_MATCHES)
}

//! One read of a page's ids, each with the key it sorted at, so a client
//! holding the jobs learns which match and in what order. It reads the
//! order's index and the filters' columns, never the jobs' checksums, and
//! by name the index alone (`jobs_by_name` holds `name_key` and `id`).

use bw_core::job::JobState;
use bw_core::ports::{JobCursor, JobOrder, JobQuery, SortBy, SortKey};
use bw_core::time::Timestamp;
use rusqlite::types::Value;
use rusqlite::{Connection, Row, params_from_iter};

use super::Conditions;
use super::order::{column, order_by};
use crate::codec::{decode_state, from_sql_int, parsed};

pub fn read(
    connection: &Connection,
    conditions: &Conditions,
    query: &JobQuery,
) -> rusqlite::Result<Vec<JobCursor>> {
    let mut statement = connection.prepare_cached(&sql(conditions, query.order))?;
    let limit = i64::try_from(query.limit).unwrap_or(i64::MAX);
    let values = conditions.values.iter().cloned().chain([Value::Integer(limit)]);
    let rows = statement.query_map(params_from_iter(values), |row| cursor(row, query.order))?;
    rows.collect()
}

/// The page's ids and keys; its last parameter is the limit.
pub fn sql(conditions: &Conditions, order: JobOrder) -> String {
    format!(
        "SELECT id, {key} FROM jobs{filters} {order} LIMIT ?",
        key = key_column(order.by),
        filters = conditions.sql(),
        order = order_by(order),
    )
}

/// The column a cursor's key is read from: the sort's own, but the whole
/// state for a state sort, as the key is a state and not its name.
fn key_column(by: SortBy) -> &'static str {
    match by {
        SortBy::State => "state",
        _ => column(by),
    }
}

fn cursor(row: &Row<'_>, order: JobOrder) -> rusqlite::Result<JobCursor> {
    let id = parsed(row, 0, "job id", |text| text.parse().ok())?;
    let key = match order.by {
        SortBy::Id => SortKey::Id,
        SortBy::Added => SortKey::Added(Timestamp(row.get(1)?)),
        SortBy::Name => SortKey::Name(row.get(1)?),
        SortBy::Size => SortKey::Size(size(row.get(1)?)),
        SortBy::State => SortKey::State(parsed(row, 1, "state", |text| {
            decode_state(text).map(JobState::from)
        })?),
        SortBy::Checksum => SortKey::Checksum(rank(row.get(1)?)?),
    };
    Ok(JobCursor {
        id,
        key,
        direction: order.direction,
    })
}

/// A `checksum_key`, a `checksum_rank` from 0 to 3.
fn rank(key: i64) -> rusqlite::Result<u8> {
    u8::try_from(key).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(1, key))
}

/// A `size_key`: -1 for an unknown size.
fn size(key: i64) -> Option<u64> {
    (key >= 0).then(|| from_sql_int(key))
}

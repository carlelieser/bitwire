//! One read of a page's ids, each with the key it sorted at as stored, so
//! a client holding the jobs learns which match and in what order. It
//! reads the order's index and the filters' columns, never the jobs'
//! checksums, and by name the index alone (`jobs_by_name` holds
//! `name_key` and `id`).

use bw_core::ports::{JobCursor, JobOrder, JobQuery};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use super::Conditions;
use super::order::{column, key, order_by};
use crate::codec::{Column, parsed};

pub fn read(
    connection: &Connection,
    conditions: &Conditions,
    query: &JobQuery,
) -> rusqlite::Result<Vec<JobCursor>> {
    let mut statement = connection.prepare_cached(&sql(conditions, query.order))?;
    let limit = i64::try_from(query.limit).unwrap_or(i64::MAX);
    let values = conditions.values().into_iter().chain([Value::Integer(limit)]);
    let rows = statement.query_map(params_from_iter(values), |row| {
        Ok(JobCursor {
            id: parsed(row, Column::new("jobs", "id", 0), |text| text.parse().ok())?,
            key: key(query.order.by, row, 1)?,
            direction: query.order.direction,
        })
    })?;
    rows.collect()
}

/// The page's ids and keys; its last parameter is the limit.
pub fn sql(conditions: &Conditions, order: JobOrder) -> String {
    format!(
        "SELECT id, {key} FROM jobs{filters} {order} LIMIT ?",
        key = column(order.by),
        filters = conditions.sql(),
        order = order_by(order, conditions.reading),
    )
}

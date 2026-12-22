//! One read of a page: its jobs, each joined with its checksums, so a page
//! costs one statement however many jobs it holds.

use bw_core::ports::{JobOrder, JobQuery, JobRecord};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use super::Conditions;
use super::order::{column, keyword, order_by};
use crate::{checksums, jobs};

pub fn read(
    connection: &Connection,
    conditions: &Conditions,
    query: &JobQuery,
) -> rusqlite::Result<Vec<JobRecord>> {
    let sql = sql(conditions, query.order);
    let mut statement = connection.prepare_cached(&sql)?;
    let limit = i64::try_from(query.limit).unwrap_or(i64::MAX);
    let values = conditions.values.iter().cloned().chain([Value::Integer(limit)]);
    let mut rows = statement.query(params_from_iter(values))?;
    let checksums_at = jobs::JOB_COLUMNS.split(", ").count() + 1;
    let mut page: Vec<JobRecord> = Vec::new();
    let mut last_id = String::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if id != last_id {
            page.push(jobs::job_from_row(row)?);
            last_id = id;
        }
        let Some(checksum) = checksums::joined(row, checksums_at)? else {
            continue;
        };
        if let Some(job) = page.last_mut() {
            job.checksums.push(checksum);
        }
    }
    Ok(page)
}

/// The page's jobs with the key they sort by; its last parameter is the
/// limit.
pub fn select(conditions: &Conditions, order: JobOrder) -> String {
    format!(
        "SELECT {columns}, {key} AS sort_key FROM jobs{filters} {order} LIMIT ?",
        columns = jobs::JOB_COLUMNS,
        key = column(order.by),
        filters = conditions.sql(),
        order = order_by(order, conditions.reading),
    )
}

/// The page's jobs, then each row of their checksums, in the page's order.
pub fn sql(conditions: &Conditions, order: JobOrder) -> String {
    let direction = keyword(order.direction);
    format!(
        "WITH page AS ({select})
         SELECT page.*, {checksums} FROM page LEFT JOIN checksums ON checksums.job_id = page.id
         ORDER BY page.sort_key {direction}, page.id {direction}, checksums.position",
        select = select(conditions, order),
        checksums = checksums::joined_columns(),
    )
}

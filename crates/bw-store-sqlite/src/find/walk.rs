//! A page that walks an index in its order, testing conditions that index
//! does not hold on each job, reads at most `WALK_BUDGET` jobs of it; when
//! those hold less than a page, it reads the filters' matches through
//! their own index and sorts them, as a page of few matches does. So a
//! filter whose matches lie far along the order costs no more than
//! sorting them, and one whose matches come often costs about a page.

use bw_core::ports::JobQuery;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params_from_iter};

use super::order::{Reading, after, column, order_by, through};
use super::{Conditions, FEW_MATCHES, page_conditions, sorted_conditions};

/// How many jobs a walked page reads in its order before it sorts the
/// filters' matches instead.
pub const WALK_BUDGET: i64 = 2 * FEW_MATCHES;

/// The page of `query`, each job as `read` gives it from the conditions
/// chosen.
pub fn find_with<T, R>(connection: &Connection, query: &JobQuery, read: R) -> rusqlite::Result<Vec<T>>
where
    R: Fn(&Connection, &Conditions, &JobQuery) -> rusqlite::Result<Vec<T>>,
{
    let Some(first) = first_read(connection, query)? else {
        return Ok(Vec::new());
    };
    let found = read(connection, &first.conditions, query)?;
    if !first.is_bounded || found.len() >= query.limit {
        return Ok(found);
    }
    match sorted_conditions(query) {
        Some(sorted) => read(connection, &sorted, query),
        None => Ok(Vec::new()),
    }
}

/// What a page reads first, and whether that read stops at the budget.
pub struct FirstRead {
    pub conditions: Conditions,
    pub is_bounded: bool,
}

/// The conditions a page of `query` reads first; `None` when no job can
/// match.
pub fn first_read(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Option<FirstRead>> {
    let Some(page) = page_conditions(connection, query)? else {
        return Ok(None);
    };
    let window = match page.is_walked {
        true => window(connection, query)?,
        false => None,
    };
    let mut conditions = page.conditions;
    let is_bounded = window.is_some();
    if let Some(window) = window {
        conditions.push(window);
    }
    Ok(Some(FirstRead {
        conditions,
        is_bounded,
    }))
}

/// Only the first `WALK_BUDGET` jobs in the page's order past its cursor;
/// `None` when fewer remain, so the walk reads them all anyway. The read
/// is of the order's index alone.
fn window(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Option<(String, Vec<Value>)>> {
    let mut past = Conditions::default();
    if let Some(cursor) = &query.after {
        past.push(after(query.order, cursor, Reading::Indexed));
    }
    let sql = format!(
        "SELECT {key}, id FROM jobs{past} {order} LIMIT 1 OFFSET ?",
        key = column(query.order.by),
        past = past.sql(),
        order = order_by(query.order, Reading::Indexed),
    );
    let mut statement = connection.prepare_cached(&sql)?;
    let values = past.values.into_iter().chain([Value::Integer(WALK_BUDGET - 1)]);
    let last = statement
        .query_row(params_from_iter(values), |row| {
            Ok((row.get::<_, Value>(0)?, row.get::<_, Value>(1)?))
        })
        .optional()?;
    Ok(last.map(|(key, id)| through(query.order, key, id)))
}

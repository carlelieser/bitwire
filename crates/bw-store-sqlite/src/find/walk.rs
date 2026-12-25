//! Rounds grow by `GROWTH`; before each, the page counts its matches and,
//! when they fit, reads them through the filters' own index instead. So a
//! page costs a few times the cheaper of walking and reading its matches.

use bw_core::ports::JobQuery;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params_from_iter};

use super::apart::{self, Placed};
use super::order::{Edge, Reading, beyond, column, order_by, through};
use super::{Conditions, FEW_MATCHES, page_conditions, sorted_conditions};

pub const WALK_BUDGET: i64 = 2 * FEW_MATCHES;
const GROWTH: i64 = 4;

pub fn find_with<T, R>(connection: &Connection, query: &JobQuery, read: R) -> rusqlite::Result<Vec<T>>
where
    T: Placed,
    R: Fn(&Connection, &Conditions, &JobQuery) -> rusqlite::Result<Vec<T>>,
{
    let Some(parts) = apart::parts(&query.filter) else {
        return find_part(connection, query, &read);
    };
    let page = |filter| {
        let part = JobQuery {
            filter,
            ..query.clone()
        };
        find_part(connection, &part, &read)
    };
    let pages = parts
        .into_iter()
        .map(page)
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(apart::merged(pages, query.order, query.limit))
}

fn find_part<T, R>(connection: &Connection, query: &JobQuery, read: &R) -> rusqlite::Result<Vec<T>>
where
    R: Fn(&Connection, &Conditions, &JobQuery) -> rusqlite::Result<Vec<T>>,
{
    let Some(page) = page_conditions(connection, query)? else {
        return Ok(Vec::new());
    };
    let walk = Walk {
        connection,
        query,
        read,
    };
    if !page.is_walked {
        return (walk.read)(connection, &page.conditions, query);
    }
    walk.rounds(&page.conditions)
}

pub struct Walk<'a, R> {
    pub connection: &'a Connection,
    pub query: &'a JobQuery,
    pub read: R,
}

impl<T, R> Walk<'_, R>
where
    R: Fn(&Connection, &Conditions, &JobQuery) -> rusqlite::Result<Vec<T>>,
{
    fn rounds(&self, conditions: &Conditions) -> rusqlite::Result<Vec<T>> {
        let mut found = Vec::new();
        let mut round = conditions.clone();
        let mut budget = WALK_BUDGET;
        loop {
            let (bounded, edge) = self.bounded(&round, budget)?;
            found.extend(self.read_rest(&bounded, found.len())?);
            let Some(edge) = edge else {
                return Ok(found);
            };
            if found.len() >= self.query.limit {
                return Ok(found);
            }
            budget = budget.saturating_mul(GROWTH);
            if self.is_search() || self.has_at_most(budget)? {
                return self.sorted();
            }
            round = conditions.clone();
            round.push(beyond(self.query.order, edge));
        }
    }

    pub fn bounded(&self, round: &Conditions, budget: i64) -> rusqlite::Result<(Conditions, Option<Edge>)> {
        let edge = self.edge(&round.indexed(), budget)?;
        let mut bounded = round.clone();
        if let Some(edge) = &edge {
            bounded.push(through(self.query.order, edge.clone()));
        }
        Ok((bounded, edge))
    }

    fn edge(&self, index: &Conditions, budget: i64) -> rusqlite::Result<Option<Edge>> {
        let sql = format!(
            "SELECT {key}, id FROM jobs{index} {order} LIMIT 1 OFFSET ?",
            key = column(self.query.order.by),
            index = index.sql(),
            order = order_by(self.query.order, Reading::Indexed),
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let values = index.values().into_iter().chain([Value::Integer(budget - 1)]);
        statement
            .query_row(params_from_iter(values), |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()
    }

    fn read_rest(&self, bounded: &Conditions, taken: usize) -> rusqlite::Result<Vec<T>> {
        let rest = JobQuery {
            limit: self.query.limit - taken,
            ..self.query.clone()
        };
        (self.read)(self.connection, bounded, &rest)
    }

    /// Every read of a search first reads every match from `jobs_fts`, so a
    /// search sorts after one round rather than read them all again.
    fn is_search(&self) -> bool {
        self.query.filter.text.is_some()
    }

    fn has_at_most(&self, budget: i64) -> rusqlite::Result<bool> {
        let Some(sorted) = sorted_conditions(self.query) else {
            return Ok(true);
        };
        let sql = format!(
            "SELECT count(*) FROM (SELECT 1 FROM jobs{} LIMIT ?)",
            sorted.sql()
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let values = sorted.values().into_iter().chain([Value::Integer(budget + 1)]);
        let count: i64 = statement.query_row(params_from_iter(values), |row| row.get(0))?;
        Ok(count <= budget)
    }

    fn sorted(&self) -> rusqlite::Result<Vec<T>> {
        match sorted_conditions(self.query) {
            Some(sorted) => (self.read)(self.connection, &sorted, self.query),
            None => Ok(Vec::new()),
        }
    }
}

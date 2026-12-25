//! A page that walks an index in its order, testing on each job conditions
//! that index does not hold, walks it in rounds: the first reads at most
//! `WALK_BUDGET` jobs of it, and each next one four times as many as the
//! last. Before each next round the page counts its matches past its
//! cursor, up to that round's length; when they are no more, it reads them
//! through the filters' own index and sorts them instead of walking it.
//! So a page costs a few times the cheaper of walking to its last job and
//! reading its matches, and `WALK_BUDGET` jobs more at most. A search
//! sorts after its first round.

use bw_core::ports::JobQuery;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params_from_iter};

use super::apart::{self, Placed};
use super::order::{Edge, Reading, beyond, column, order_by, through};
use super::{Conditions, FEW_MATCHES, page_conditions, sorted_conditions};

/// How many jobs a walked page's first round reads in its order.
pub const WALK_BUDGET: i64 = 2 * FEW_MATCHES;
/// How many times more each round reads than the last.
const GROWTH: i64 = 4;

/// The page of `query`, each job as `read` gives it from the conditions
/// chosen.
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

/// The page of `query`, whose ids one statement binds.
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

/// A walked page of `query`, read through `read`.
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

    /// `round`, kept to its first `budget` jobs of the index it reads,
    /// and the last of them; no edge when fewer remain.
    pub fn bounded(&self, round: &Conditions, budget: i64) -> rusqlite::Result<(Conditions, Option<Edge>)> {
        let edge = self.edge(&round.indexed(), budget)?;
        let mut bounded = round.clone();
        if let Some(edge) = &edge {
            bounded.push(through(self.query.order, edge.clone()));
        }
        Ok((bounded, edge))
    }

    /// The `budget`-th job `index` keeps, in the page's order; the read is
    /// of the index alone.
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

    /// The jobs of `bounded` after the `taken` already found.
    fn read_rest(&self, bounded: &Conditions, taken: usize) -> rusqlite::Result<Vec<T>> {
        let rest = JobQuery {
            limit: self.query.limit - taken,
            ..self.query.clone()
        };
        (self.read)(self.connection, bounded, &rest)
    }

    /// Every read of a search, a round or a count, first reads every match
    /// from `jobs_fts`, so a search sorts its matches after one round
    /// rather than read them all again for each next one.
    fn is_search(&self) -> bool {
        self.query.filter.text.is_some()
    }

    /// Whether the page's matches past its cursor are `budget` or fewer,
    /// counted through the filters' own index.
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

//! Pages of the jobs a [`JobQuery`] matches, in its order (FEATURES F-3.4,
//! §5 "Sorting and order"). Every condition is fixed SQL text and every
//! value a bound parameter, so nothing a client types reaches the SQL, and
//! search words are quoted FTS5 strings, so none of them is read as query
//! syntax.

mod order;
mod page;
#[cfg(test)]
mod plan_tests;

use bw_core::ports::{JobMatch, JobQuery, JobRecord};
use bw_core::search::SearchText;
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use crate::codec::{from_sql_int, to_sql_int};

/// A text search with more matches than this reads the page from the
/// order's index, testing each job against the set of matches; one with
/// fewer reads its matches and sorts them, which is cheaper than walking
/// the index past jobs that do not match.
const FEW_MATCHES: i64 = 2_000;

#[derive(Default)]
struct Conditions {
    clauses: Vec<String>,
    values: Vec<Value>,
}

impl Conditions {
    fn add(&mut self, clause: &str, value: impl Into<Value>) {
        self.clauses.push(clause.to_owned());
        self.values.push(value.into());
    }

    fn add_optional<T: Into<Value>>(&mut self, clause: &str, value: Option<T>) {
        if let Some(value) = value {
            self.add(clause, value);
        }
    }

    fn sql(&self) -> String {
        if self.clauses.is_empty() {
            return String::new();
        }
        format!(" WHERE {}", self.clauses.join(" AND "))
    }
}

pub fn find(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Vec<JobRecord>> {
    match page_conditions(connection, query)? {
        Some(conditions) => page::read(connection, &conditions, query),
        None => Ok(Vec::new()),
    }
}

/// How many jobs `filter` matches in all. The index holds one row a job,
/// so a search without other filters is counted from it alone.
pub fn count(connection: &Connection, filter: &JobMatch) -> rusqlite::Result<u64> {
    let Some(conditions) = filtered(connection, filter, Plan::Lookup)? else {
        return Ok(0);
    };
    let text_only = JobMatch {
        text: filter.text.clone(),
        ..JobMatch::default()
    };
    let is_search_alone = filter.text.is_some() && *filter == text_only;
    let sql = if is_search_alone {
        "SELECT count(*) FROM jobs_fts WHERE jobs_fts MATCH ?".to_owned()
    } else {
        format!("SELECT count(*) FROM jobs{}", conditions.sql())
    };
    let mut statement = connection.prepare_cached(&sql)?;
    let total: i64 = statement.query_row(params_from_iter(&conditions.values), |row| row.get(0))?;
    Ok(from_sql_int(total))
}

/// What a page of `query` keeps; `None` when no job can match.
fn page_conditions(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Option<Conditions>> {
    let Some(mut conditions) = filtered(connection, &query.filter, Plan::ByMatches)? else {
        return Ok(None);
    };
    if let Some(cursor) = &query.after {
        let (clause, values) = order::after(query.order, cursor);
        conditions.clauses.push(clause);
        conditions.values.extend(values);
    }
    Ok(Some(conditions))
}

/// How a text search finds its jobs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// Each match looked up by rowid.
    Lookup,
    /// Looked up when there are few matches, else tested on each job the
    /// order's index reads.
    ByMatches,
}

/// Every condition of `filter`; `None` when its text has no words.
fn filtered(connection: &Connection, filter: &JobMatch, plan: Plan) -> rusqlite::Result<Option<Conditions>> {
    let mut conditions = conditions(filter);
    let Some(text) = &filter.text else {
        return Ok(Some(conditions));
    };
    let Some(terms) = fts_terms(text) else {
        return Ok(None);
    };
    let is_index_read = plan == Plan::ByMatches && has_many_matches(connection, &terms)?;
    let clause = if is_index_read {
        "+rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)"
    } else {
        "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)"
    };
    conditions.add(clause, terms);
    Ok(Some(conditions))
}

/// The filters other than the text.
fn conditions(filter: &JobMatch) -> Conditions {
    let mut conditions = Conditions::default();
    if !filter.states.is_empty() {
        add_states(&mut conditions, filter);
    }
    conditions.add_optional("queue_id = ?", filter.queue.map(|queue| queue.to_string()));
    conditions.add_optional("created_at >= ?", filter.added.since.map(|at| at.0));
    conditions.add_optional("created_at < ?", filter.added.before.map(|at| at.0));
    conditions.add_optional("size_key >= ?", filter.size.min.map(to_sql_int));
    let max = filter.size.max.map(to_sql_int);
    conditions.add_optional("size_key BETWEEN 0 AND ?", max);
    conditions
}

/// One parameter a state, so a single state is an equality the state
/// index reads in id order.
fn add_states(conditions: &mut Conditions, filter: &JobMatch) {
    let marks = vec!["?"; filter.states.len()].join(", ");
    conditions.clauses.push(format!("state_name IN ({marks})"));
    let names = filter
        .states
        .iter()
        .map(|state| Value::from(state.name().to_owned()));
    conditions.values.extend(names);
}

fn has_many_matches(connection: &Connection, terms: &str) -> rusqlite::Result<bool> {
    let probe = "SELECT count(*) FROM (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?1 LIMIT ?2)";
    let mut statement = connection.prepare_cached(probe)?;
    let count: i64 = statement.query_row(params![terms, FEW_MATCHES + 1], |row| row.get(0))?;
    Ok(count > FEW_MATCHES)
}

/// Each word as a quoted prefix term; FTS5 ANDs them. A search word
/// holds no quote, so none ends its string early.
fn fts_terms(text: &SearchText) -> Option<String> {
    let terms: Vec<String> = text.words().iter().map(|word| format!("\"{word}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

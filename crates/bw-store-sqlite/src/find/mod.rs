//! Every condition is fixed SQL text and every value a bound parameter, so
//! nothing a client types reaches the SQL; search words are quoted FTS5
//! strings, so none is read as query syntax.

mod apart;
#[cfg(test)]
mod fixture;
mod ids;
#[cfg(test)]
mod ids_plan_tests;
mod list;
#[cfg(test)]
mod list_tests;
mod named;
mod neighbours;
mod order;
mod page;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod result_tests;
mod route;
mod states;
#[cfg(test)]
mod visits;
mod walk;
#[cfg(test)]
mod walk_tests;

use bw_core::ports::{FoundJobs, JobCursor, JobMatch, JobOrder, JobQuery};
use bw_core::search::SearchText;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use self::order::Reading;
use self::route::{Read, filter_read, has_many_matches};
use self::states::{StateColumn, add_states};
use crate::codec::{from_sql_int, to_sql_int};

pub use self::list::{list_job_ids, list_jobs};
pub use self::neighbours::id_prefix_lengths;

/// Searches or filters keeping fewer jobs than this read and sort them,
/// which is cheaper than walking the order's index past jobs that miss.
const FEW_MATCHES: i64 = 2_000;

#[derive(Clone)]
struct Clause {
    sql: String,
    values: Vec<Value>,
}

#[derive(Clone, Default)]
struct Conditions {
    clauses: Vec<Clause>,
    reading: Reading,
}

impl Conditions {
    fn add(&mut self, clause: &str, value: impl Into<Value>) {
        self.push((clause.to_owned(), vec![value.into()]));
    }

    fn add_optional<T: Into<Value>>(&mut self, clause: &str, value: Option<T>) {
        if let Some(value) = value {
            self.add(clause, value);
        }
    }

    fn push(&mut self, (sql, values): (String, Vec<Value>)) {
        self.clauses.push(Clause { sql, values });
    }

    /// Clauses written `+column` are tested on each job the index reads.
    fn indexed(&self) -> Self {
        let clauses = self.clauses.iter().filter(|clause| !clause.sql.starts_with('+'));
        Self {
            clauses: clauses.cloned().collect(),
            reading: self.reading,
        }
    }

    fn values(&self) -> Vec<Value> {
        self.clauses
            .iter()
            .flat_map(|clause| clause.values.iter().cloned())
            .collect()
    }

    fn sql(&self) -> String {
        let clauses: Vec<&str> = self.clauses.iter().map(|clause| clause.sql.as_str()).collect();
        #[cfg(test)]
        let clauses = visits::counted(clauses);
        if clauses.is_empty() {
            return String::new();
        }
        format!(" WHERE {}", clauses.join(" AND "))
    }
}

/// The cursor carries the key as stored, so a page follows on even from a
/// key the engine would now fold otherwise.
pub fn find(connection: &Connection, query: &JobQuery) -> rusqlite::Result<FoundJobs> {
    let page = walk::find_with(connection, query, page::read)?;
    let next = page.last().map(|last| JobCursor {
        id: last.job.id,
        key: last.key.clone(),
        direction: query.order.direction,
    });
    let jobs = page.into_iter().map(|sorted| sorted.job).collect();
    Ok(FoundJobs { jobs, next })
}

/// The index holds one row a job, so a search without other filters is
/// counted from it alone.
pub fn count(connection: &Connection, filter: &JobMatch) -> rusqlite::Result<u64> {
    let Some(parts) = apart::parts(filter) else {
        return counted(connection, filter);
    };
    parts.iter().map(|part| counted(connection, part)).sum()
}

fn counted(connection: &Connection, filter: &JobMatch) -> rusqlite::Result<u64> {
    let Some(conditions) = filtered(filter) else {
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
    let total: i64 = statement.query_row(params_from_iter(conditions.values()), |row| row.get(0))?;
    Ok(from_sql_int(total))
}

struct PageRead {
    conditions: Conditions,
    is_walked: bool,
}

fn page_conditions(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Option<PageRead>> {
    let Some(mut page) = page_filtered(connection, &query.filter, query.order)? else {
        return Ok(None);
    };
    if let Some(cursor) = &query.after {
        let reading = page.conditions.reading;
        page.conditions.push(order::after(query.order, cursor, reading));
    }
    Ok(Some(page))
}

fn sorted_conditions(query: &JobQuery) -> Option<Conditions> {
    let mut conditions = sorted(&query.filter)?;
    if let Some(cursor) = &query.after {
        let reading = order::seeking(query.order, &query.filter);
        conditions.push(order::after(query.order, cursor, reading));
    }
    Some(conditions)
}

fn sorted(filter: &JobMatch) -> Option<Conditions> {
    let conditions = filtered(filter)?;
    Some(Conditions {
        reading: Reading::Sorted,
        ..conditions
    })
}

fn filtered(filter: &JobMatch) -> Option<Conditions> {
    let terms = search_terms(filter)?;
    if named::is_named(filter) {
        return Some(named::conditions_of(filter));
    }
    let mut conditions = conditions(filter, None);
    conditions.add_optional(
        "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)",
        terms,
    );
    Some(conditions)
}

/// `Some(None)` without text, `None` for text without words.
fn search_terms(filter: &JobMatch) -> Option<Option<String>> {
    match &filter.text {
        Some(text) => fts_terms(text).map(Some),
        None => Some(None),
    }
}

/// Filters that keep many jobs are tested on each job the order's index
/// reads, so the page stops after a page of them.
fn page_filtered(
    connection: &Connection,
    filter: &JobMatch,
    order: JobOrder,
) -> rusqlite::Result<Option<PageRead>> {
    let Some(terms) = search_terms(filter) else {
        return Ok(None);
    };
    if named::is_named(filter) {
        return Ok(Some(named::page(filter, order)));
    }
    let is_index_read = match &terms {
        Some(terms) => has_many_matches(connection, terms)?,
        None => true,
    };
    if !is_index_read {
        return Ok(sorted(filter).map(|conditions| PageRead {
            conditions,
            is_walked: false,
        }));
    }
    let read = filter_read(connection, filter, order)?;
    let mut conditions = conditions(filter, read.index_column(order.by));
    let is_tested = terms.is_some() || conditions.clauses.len() > 1;
    let is_walked = match read {
        Read::Walked => true,
        Read::InOrder(_) => is_tested,
        Read::Sorted => false,
    };
    if read == Read::Sorted {
        conditions.reading = Reading::Sorted;
    }
    conditions.add_optional(
        "+rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)",
        terms,
    );
    Ok(Some(PageRead {
        conditions,
        is_walked,
    }))
}

/// Every filter column but `walked` is written `+column`, so SQLite reads
/// none of their indexes.
fn conditions(filter: &JobMatch, walked: Option<&str>) -> Conditions {
    let column = |name: &str| match walked {
        Some(order) if order != name => format!("+{name}"),
        _ => name.to_owned(),
    };
    let mut conditions = Conditions::default();
    if !filter.states.is_empty() {
        let states = match walked {
            Some("state_rank") => StateColumn::Rank,
            _ => StateColumn::Name(column("state_name")),
        };
        add_states(&mut conditions, filter, &states);
    }
    let queue = filter.queue.map(|queue| queue.to_string());
    conditions.add_optional(&format!("{} = ?", column("queue_id")), queue);
    let added = column("created_at");
    conditions.add_optional(&format!("{added} >= ?"), filter.added.since.map(|at| at.0));
    conditions.add_optional(&format!("{added} < ?"), filter.added.before.map(|at| at.0));
    let size = column("size_key");
    conditions.add_optional(&format!("{size} >= ?"), filter.size.min.map(to_sql_int));
    let max = filter.size.max.map(to_sql_int);
    conditions.add_optional(&format!("{size} BETWEEN 0 AND ?"), max);
    let category = filter.category.clone();
    conditions.add_optional(&format!("{} = ?", column("category")), category);
    conditions
}

/// A search word holds no quote, so none ends its string early.
fn fts_terms(text: &SearchText) -> Option<String> {
    let terms: Vec<String> = text.words().iter().map(|word| format!("\"{word}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

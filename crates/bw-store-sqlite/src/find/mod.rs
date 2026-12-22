//! Pages of the jobs a [`JobQuery`] matches, in its order (FEATURES F-3.4,
//! §5 "Sorting and order"). Every condition is fixed SQL text and every
//! value a bound parameter, so nothing a client types reaches the SQL, and
//! search words are quoted FTS5 strings, so none of them is read as query
//! syntax.

#[cfg(test)]
mod fixture;
mod order;
mod page;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod result_tests;
mod route;
mod walk;
#[cfg(test)]
mod walk_tests;

use bw_core::job::JobState;
use bw_core::ports::{FoundJobs, JobCursor, JobMatch, JobOrder, JobQuery};
use bw_core::search::SearchText;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use self::order::Reading;
use self::route::{Read, filter_read, has_many_matches};
use crate::codec::{from_sql_int, to_sql_int};

/// A text search, or filters, keeping more jobs than this walk the order's
/// index as `walk` lets them; ones keeping fewer read their jobs and sort
/// them, which is cheaper than walking the index past jobs that miss.
const FEW_MATCHES: i64 = 2_000;

/// One condition of a read and the values of its parameters.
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

    /// The clauses an index reads: those written `+column` are tested on
    /// each job it reads instead.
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
        let clauses = walk_tests::counted(clauses);
        if clauses.is_empty() {
            return String::new();
        }
        format!(" WHERE {}", clauses.join(" AND "))
    }
}

/// The page of `query`; its cursor carries the key the last job sorted at
/// as stored, so a page follows on even from a key the engine would now
/// fold otherwise.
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

/// How many jobs `filter` matches in all. The index holds one row a job,
/// so a search without other filters is counted from it alone.
pub fn count(connection: &Connection, filter: &JobMatch) -> rusqlite::Result<u64> {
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

/// What a page keeps, and whether it reads an index in the page's order
/// testing, on each job, conditions that index does not hold.
struct PageRead {
    conditions: Conditions,
    is_walked: bool,
}

/// What a page of `query` keeps; `None` when no job can match.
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

/// What a page of `query` keeps, read as a count reads it, then sorted.
fn sorted_conditions(query: &JobQuery) -> Option<Conditions> {
    let mut conditions = sorted(&query.filter)?;
    if let Some(cursor) = &query.after {
        let reading = order::seeking(query.order, &query.filter);
        conditions.push(order::after(query.order, cursor, reading));
    }
    Some(conditions)
}

/// The conditions of `filter` as a count reads them, for a page that
/// sorts what they keep.
fn sorted(filter: &JobMatch) -> Option<Conditions> {
    let conditions = filtered(filter)?;
    Some(Conditions {
        reading: Reading::Sorted,
        ..conditions
    })
}

/// Every condition of `filter` as a count reads them: each filter through
/// its index, and a search's matches by rowid; `None` when its text has
/// no words.
fn filtered(filter: &JobMatch) -> Option<Conditions> {
    let terms = search_terms(filter)?;
    let mut conditions = conditions(filter, None);
    conditions.add_optional(
        "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)",
        terms,
    );
    Some(conditions)
}

/// The terms of `filter`'s text: `Some(None)` without text, `None` for
/// text without words.
fn search_terms(filter: &JobMatch) -> Option<Option<String>> {
    match &filter.text {
        Some(text) => fts_terms(text).map(Some),
        None => Some(None),
    }
}

/// Every condition of `filter` as a page in `order` reads them. A search
/// or filters that keep few jobs read them and sort them; ones that keep
/// many are tested on each job the order's index reads, so the page stops
/// after a page of them.
fn page_filtered(
    connection: &Connection,
    filter: &JobMatch,
    order: JobOrder,
) -> rusqlite::Result<Option<PageRead>> {
    let Some(terms) = search_terms(filter) else {
        return Ok(None);
    };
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

/// The filters other than the text. With `walked`, the column whose index
/// the page reads in order, every other filter column is written
/// `+column`, so SQLite reads none of their indexes.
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

/// The column a filter's states are tested on: a page walked in state
/// order tests their ranks on `state_rank`, so it reads only their part of
/// the rank index; any other read tests their names, as written.
enum StateColumn {
    Rank,
    Name(String),
}

impl StateColumn {
    fn sql(&self) -> &str {
        match self {
            Self::Rank => "state_rank",
            Self::Name(column) => column,
        }
    }

    fn value(&self, state: JobState) -> Value {
        match self {
            Self::Rank => Value::Integer(i64::from(state.rank())),
            Self::Name(_) => Value::from(state.name().to_owned()),
        }
    }
}

/// One parameter a state, so a single state is an equality the state
/// index reads in id order.
fn add_states(conditions: &mut Conditions, filter: &JobMatch, column: &StateColumn) {
    let marks = vec!["?"; filter.states.len()].join(", ");
    let values = filter.states.iter().map(|&state| column.value(state)).collect();
    conditions.push((format!("{} IN ({marks})", column.sql()), values));
}

/// Each word as a quoted prefix term; FTS5 ANDs them. A search word
/// holds no quote, so none ends its string early.
fn fts_terms(text: &SearchText) -> Option<String> {
    let terms: Vec<String> = text.words().iter().map(|word| format!("\"{word}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

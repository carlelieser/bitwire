//! Pages of the jobs a [`JobQuery`] matches, in its order (FEATURES F-3.4,
//! §5 "Sorting and order"). Every condition is fixed SQL text and every
//! value a bound parameter, so nothing a client types reaches the SQL, and
//! search words are quoted FTS5 strings, so none of them is read as query
//! syntax.

mod ids;
#[cfg(test)]
mod ids_plan_tests;
mod order;
mod page;
#[cfg(test)]
mod plan_tests;

use bw_core::ports::{JobCursor, JobMatch, JobOrder, JobPage, JobQuery, JobRecord, SortBy};
use bw_core::search::SearchText;
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use self::order::column;
use crate::codec::{from_sql_int, to_sql_int};

/// A text search, or filters, keeping more jobs than this read the page
/// from the order's index, testing each job; ones keeping fewer read their
/// jobs and sort them, which is cheaper than walking the index past jobs
/// that do not match.
const FEW_MATCHES: i64 = 2_000;

/// One search word, with a space before it, starts a word of the row's
/// own search words, the ones `jobs_fts` holds for it: as `"word"*` there,
/// since the words hold no space and the index splits only at spaces.
const WORD_OF_ROW: &str = "instr(' ' || bw_search_words(name, input), ?) > 0";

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

/// The page [`find`] reads, as each job's id and sort key; it reads no
/// job row past the order's index and the filters' columns.
pub fn find_ids(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Vec<JobCursor>> {
    match page_conditions(connection, query)? {
        Some(conditions) => ids::read(connection, &conditions, query),
        None => Ok(Vec::new()),
    }
}

/// How many jobs `filter` matches in all. The index holds one row a job,
/// so a search without other filters is counted from it alone.
/// A page `read` reads and, when [`JobQuery::has_total`], its filter's
/// total, in one transaction so the two agree.
pub fn listed<T>(
    connection: &mut Connection,
    query: &JobQuery,
    read: fn(&Connection, &JobQuery) -> rusqlite::Result<Vec<T>>,
) -> rusqlite::Result<JobPage<T>> {
    let transaction = connection.transaction()?;
    let items = read(&transaction, query)?;
    let total = match query.has_total() {
        true => Some(count(&transaction, &query.filter)?),
        false => None,
    };
    transaction.commit()?;
    Ok(JobPage { items, total })
}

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
    let Some(mut conditions) = filtered(connection, &query.filter, Plan::Page(query.order))? else {
        return Ok(None);
    };
    if let Some(cursor) = &query.after {
        let (clause, values) = order::after(query.order, cursor);
        conditions.clauses.push(clause);
        conditions.values.extend(values);
    }
    Ok(Some(conditions))
}

/// What a read of matches is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// A count: each filter reads its index, and a search looks up its
    /// matches by rowid.
    Lookup,
    /// A page in this order. Filters or a search that keep few jobs read
    /// them and sort them; ones that keep many are tested on each job the
    /// order's index reads, so the page stops after a page of them.
    Page(JobOrder),
}

/// Every condition of `filter`; `None` when its text has no words.
fn filtered(connection: &Connection, filter: &JobMatch, plan: Plan) -> rusqlite::Result<Option<Conditions>> {
    let terms = match &filter.text {
        Some(text) => match fts_terms(text) {
            Some(terms) => Some(terms),
            None => return Ok(None),
        },
        None => None,
    };
    if !filter.ids.is_empty() {
        return Ok(Some(searched_by_row(filter)));
    }
    let Plan::Page(order) = plan else {
        let mut conditions = conditions(filter, None);
        conditions.add_optional(
            "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)",
            terms,
        );
        return Ok(Some(conditions));
    };
    let is_index_read = match &terms {
        Some(terms) => has_many_matches(connection, terms)?,
        None => true,
    };
    let walked = is_index_read && is_order_walked(connection, filter, order)?;
    let mut conditions = conditions(filter, walked.then_some(column(order.by)));
    let clause = if is_index_read {
        "+rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)"
    } else {
        "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)"
    };
    conditions.add_optional(clause, terms);
    Ok(Some(conditions))
}

/// The conditions of a list of ids (at most 1,000 on the wire): the named
/// jobs are read by their primary key and the search is tested on each
/// row's words, so the search's other matches, however many, are never
/// read. FTS5 answers a prefix term only by merging its whole doclist, so
/// a lookup of the index by rowid costs that merge for each named job.
fn searched_by_row(filter: &JobMatch) -> Conditions {
    let mut conditions = conditions(filter, None);
    let words = filter.text.as_ref().map_or(&[][..], SearchText::words);
    for word in words {
        conditions.add(WORD_OF_ROW, format!(" {word}"));
    }
    conditions
}

/// Whether a page in `order` should walk the order's index, testing the
/// filters on each job, rather than read the filters' index and sort what
/// they keep: when they keep many jobs and no index of theirs holds them
/// in the order.
fn is_order_walked(connection: &Connection, filter: &JobMatch, order: JobOrder) -> rusqlite::Result<bool> {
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

/// The filters other than the text. With `walked`, the column a walked
/// page reads in order, every other filter column is written `+column`,
/// so SQLite reads none of their indexes; a page walked in state order
/// tests the states on `state_rank`, so it reads only their part of the
/// rank index.
fn conditions(filter: &JobMatch, walked: Option<&str>) -> Conditions {
    let column = |name: &str| match walked {
        Some(order) if order != name => format!("+{name}"),
        _ => name.to_owned(),
    };
    let mut conditions = Conditions::default();
    if !filter.states.is_empty() {
        let is_by_rank = walked == Some("state_rank");
        let state = if is_by_rank { "state_rank" } else { "state_name" };
        add_states(&mut conditions, filter, (&column(state), is_by_rank));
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
    if !filter.ids.is_empty() {
        add_ids(&mut conditions, filter);
    }
    conditions
}

/// One parameter an id, looked up in the primary key.
fn add_ids(conditions: &mut Conditions, filter: &JobMatch) {
    let marks = vec!["?"; filter.ids.len()].join(", ");
    conditions.clauses.push(format!("id IN ({marks})"));
    let ids = filter.ids.iter().map(|id| Value::from(id.to_string()));
    conditions.values.extend(ids);
}

/// One parameter a state, so a single state is an equality the state
/// index reads in id order; each state's rank when `is_by_rank`.
fn add_states(conditions: &mut Conditions, filter: &JobMatch, (column, is_by_rank): (&str, bool)) {
    let marks = vec!["?"; filter.states.len()].join(", ");
    conditions.clauses.push(format!("{column} IN ({marks})"));
    let values = filter.states.iter().map(|state| match is_by_rank {
        true => Value::Integer(i64::from(state.rank())),
        false => Value::from(state.name().to_owned()),
    });
    conditions.values.extend(values);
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

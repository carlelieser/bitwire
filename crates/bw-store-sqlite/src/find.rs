//! Pages of the jobs a [`JobQuery`] matches (FEATURES F-3.4). Every
//! condition is fixed SQL text and every value a bound parameter, so
//! nothing a client types reaches the SQL, and search words are quoted
//! FTS5 strings, so none of them is read as query syntax.

use bw_core::ports::{JobMatch, JobQuery, JobRecord};
use bw_core::search::SearchText;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use crate::codec::to_sql_int;
use crate::{checksums, jobs};

/// A job's state without its details: `failed:network` is `failed`.
const STATE_NAME: &str = "substr(state, 1, instr(state || ':', ':') - 1)";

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
        let mut sql = format!("SELECT {} FROM jobs", jobs::JOB_COLUMNS);
        if !self.clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&self.clauses.join(" AND "));
        }
        sql.push_str(" ORDER BY id LIMIT ?");
        sql
    }
}

pub fn find(connection: &Connection, query: &JobQuery) -> rusqlite::Result<Vec<JobRecord>> {
    let Some(mut conditions) = conditions(&query.filter) else {
        return Ok(Vec::new());
    };
    conditions.add_optional("id > ?", query.after.map(|after| after.to_string()));
    let limit = i64::try_from(query.limit).unwrap_or(i64::MAX);
    let mut statement = connection.prepare(&conditions.sql())?;
    let values = conditions.values.into_iter().chain([Value::Integer(limit)]);
    let rows = statement.query_map(params_from_iter(values), jobs::job_from_row)?;
    rows.map(|row| {
        let job = row?;
        let checksums = checksums::of_job(connection, job.id)?;
        Ok(JobRecord { checksums, ..job })
    })
    .collect()
}

/// `None` when the filter's text has no words, so no job matches.
fn conditions(filter: &JobMatch) -> Option<Conditions> {
    let mut conditions = Conditions::default();
    if let Some(text) = &filter.text {
        let terms = fts_terms(text)?;
        conditions.add(
            "rowid IN (SELECT rowid FROM jobs_fts WHERE jobs_fts MATCH ?)",
            terms,
        );
    }
    if !filter.states.is_empty() {
        let names: Vec<&str> = filter.states.iter().map(|state| state.name()).collect();
        let clause = format!("{STATE_NAME} IN (SELECT value FROM json_each(?))");
        conditions.add(&clause, serde_json::json!(names).to_string());
    }
    conditions.add_optional("queue_id = ?", filter.queue.map(|queue| queue.to_string()));
    conditions.add_optional("created_at >= ?", filter.added.since.map(|at| at.0));
    conditions.add_optional("created_at < ?", filter.added.before.map(|at| at.0));
    conditions.add_optional("total_bytes >= ?", filter.size.min.map(to_sql_int));
    conditions.add_optional("total_bytes <= ?", filter.size.max.map(to_sql_int));
    conditions.add_optional("category = ?", filter.category.clone());
    Some(conditions)
}

/// Each word as a quoted prefix term; FTS5 ANDs them. A search word
/// holds no quote, so none ends its string early.
fn fts_terms(text: &SearchText) -> Option<String> {
    let terms: Vec<String> = text.words().iter().map(|word| format!("\"{word}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

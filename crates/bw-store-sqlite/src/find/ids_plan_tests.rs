//! The plans of an ids-only page: by name it reads the name index alone,
//! and a list of ids searches the primary key, beside a search too.

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SortBy};
use bw_core::search::SearchText;
use rusqlite::Connection;
use rusqlite::types::Value;

use super::plan_tests::{assert_reads, by, filled, plan};
use super::{Plan, filtered, ids, page, page_conditions};
use crate::SqliteStore;

/// The plan of the statement an ids-only page of `query` runs; every line
/// reads for the page.
fn ids_plan(connection: &Connection, query: &JobQuery) -> Vec<(String, bool)> {
    let conditions = page_conditions(connection, query)
        .expect("conditions")
        .expect("a filter that can match");
    let mut values = conditions.values.clone();
    values.push(Value::Integer(101));
    let lines = plan(connection, &ids::sql(&conditions, query.order), values);
    lines.into_iter().map(|(line, _)| (line, true)).collect()
}

fn first_page(filter: JobMatch, order: JobOrder) -> JobQuery {
    JobQuery {
        filter,
        order,
        after: None,
        limit: 101,
    }
}

#[test]
fn ids_by_name_read_the_name_index_alone() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let order = by(SortBy::Name, Direction::Descending);

    let plan = ids_plan(&connection, &first_page(JobMatch::default(), order));

    assert_reads(&plan, "COVERING INDEX jobs_by_name", true);
}

#[test]
fn a_list_of_ids_searches_the_primary_key() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let filter = JobMatch {
        ids: vec![JobId::from_parts(1, 1), JobId::from_parts(2, 1)],
        ..JobMatch::default()
    };

    let plan = ids_plan(&connection, &first_page(filter, JobOrder::default()));

    assert_reads(&plan, "INDEX sqlite_autoindex_jobs_1 (id=?)", true);
}

/// Whether `plan` reads the search's index only by rowid, one job's row
/// at a time: FTS5 names a rowid equality `=` and a match `M` in its index
/// string, and a list of every match would show as a subquery.
fn reads_matches_by_row(plan: &[(String, bool)]) -> bool {
    let searches: Vec<&str> = plan
        .iter()
        .map(|line| line.0.as_str())
        .filter(|line| line.contains("jobs_fts"))
        .collect();
    let is_listed = plan.iter().any(|line| line.0.starts_with("LIST SUBQUERY"));
    let is_by_row = searches.iter().all(|line| line.ends_with(":=M1"));
    !searches.is_empty() && is_by_row && !is_listed
}

/// A list of ids beside a word every job has reads the named jobs by
/// their primary key and tests the word on each, for the page, its ids,
/// and its count, so it never reads the word's other matches.
#[test]
fn a_list_of_ids_beside_a_search_tests_the_search_on_each_job() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let filter = JobMatch {
        text: Some(SearchText::parse("common").expect("query within limits")),
        ids: vec![JobId::from_parts(1, 1), JobId::from_parts(2, 1)],
        ..JobMatch::default()
    };
    let query = first_page(filter.clone(), by(SortBy::Name, Direction::Ascending));
    let conditions = page_conditions(&connection, &query)
        .expect("conditions")
        .expect("a filter that can match");
    let mut values = conditions.values.clone();
    values.push(Value::Integer(101));
    let counted = filtered(&connection, &filter, Plan::Lookup)
        .expect("conditions")
        .expect("a filter that can match");
    let count_sql = format!("SELECT count(*) FROM jobs{}", counted.sql());

    let plans = [
        plan(&connection, &page::sql(&conditions, query.order), values.clone()),
        plan(&connection, &ids::sql(&conditions, query.order), values),
        plan(&connection, &count_sql, counted.values.clone()),
    ];

    for plan in plans {
        assert!(
            plan.iter()
                .any(|line| line.0.contains("sqlite_autoindex_jobs_1 (id=?)")),
            "{plan:?}"
        );
        assert!(reads_matches_by_row(&plan), "{plan:?}");
    }
}

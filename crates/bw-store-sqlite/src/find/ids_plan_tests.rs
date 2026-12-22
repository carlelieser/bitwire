//! The plans of an ids-only page: by name it reads the name index alone,
//! and a list of ids searches the primary key, beside a search too.

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SortBy};
use rusqlite::Connection;
use rusqlite::types::Value;

use super::fixture::{by, filled, first_page, text};
use super::plan_tests::{assert_reads, plan};
use super::{filtered, ids, page, page_conditions};
use crate::SqliteStore;

/// The conditions a page of `query` reads, which must not walk, and their
/// values with the page's limit.
fn unwalked(connection: &Connection, query: &JobQuery) -> (super::Conditions, Vec<Value>) {
    let page = page_conditions(connection, query)
        .expect("conditions")
        .expect("a filter that can match");
    assert!(!page.is_walked, "{query:?} walks");
    let mut values = page.conditions.values();
    values.push(Value::Integer(101));
    (page.conditions, values)
}

/// The plan of the statement an ids-only page of `query` runs; every line
/// reads for the page.
fn ids_plan(connection: &Connection, query: &JobQuery) -> Vec<(String, bool)> {
    let (conditions, values) = unwalked(connection, query);
    let lines = plan(connection, &ids::sql(&conditions, query.order), values);
    lines.into_iter().map(|(line, _)| (line, true)).collect()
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

/// A list of ids beside a word every job has reads the named jobs by
/// their primary key and tests the word on each, for the page, its ids,
/// and its count, so it never reads the search index at all; nor does it
/// walk, so no round or probe reads it either.
#[test]
fn a_list_of_ids_beside_a_search_tests_the_search_on_each_job() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let filter = JobMatch {
        ids: vec![JobId::from_parts(1, 1), JobId::from_parts(2, 1)],
        ..text("common")
    };
    let query = first_page(filter.clone(), by(SortBy::Name, Direction::Ascending));
    let (conditions, values) = unwalked(&connection, &query);
    let counted = filtered(&filter).expect("a filter that can match");
    let count_sql = format!("SELECT count(*) FROM jobs{}", counted.sql());

    let plans = [
        plan(&connection, &page::sql(&conditions, query.order), values.clone()),
        plan(&connection, &ids::sql(&conditions, query.order), values),
        plan(&connection, &count_sql, counted.values()),
    ];

    for plan in plans {
        assert!(
            plan.iter()
                .any(|line| line.0.contains("sqlite_autoindex_jobs_1 (id=?)")),
            "{plan:?}"
        );
        assert!(plan.iter().all(|line| !line.0.contains("jobs_fts")), "{plan:?}");
    }
}

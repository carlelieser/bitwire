//! The plans of an ids-only page: by name it reads the name index alone,
//! and a list of ids searches the primary key.

use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SortBy};
use rusqlite::Connection;
use rusqlite::types::Value;

use super::plan_tests::{assert_reads, by, filled, plan};
use super::{ids, page_conditions};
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

    assert_reads(&plan, "USING INDEX sqlite_autoindex_jobs_1 (id=?)", true);
}

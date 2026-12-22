//! The plans SQLite picks for a page and a count: each filter and order
//! reads its index, and a page in an index's order needs no sort.

use bw_core::ids::QueueId;
use bw_core::job::JobState;
use bw_core::ports::{Direction, JobMatch, JobOrder, JobQuery, SizeRange, SortBy, TimeRange};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use rusqlite::Connection;
use rusqlite::types::Value;

use super::{FEW_MATCHES, Plan, filtered, page, page_conditions};
use crate::SqliteStore;

/// One more job named `common` than `FEW_MATCHES`, and one named `rare`.
fn filled(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO queues (id, name, max_active) VALUES ('q', 'Main', 3);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x <= {FEW_MATCHES})
             INSERT INTO jobs (id, queue_id, name, input, state, created_at, name_key)
             SELECT printf('%026d', x), 'q', iif(x = 0, 'rare', 'common'), 'https://example.com/', 'queued', x, ''
             FROM n;"
        ))
        .expect("fill");
}

fn details(connection: &Connection, sql: &str, values: Vec<Value>) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("explain");
    let rows = statement
        .query_map(rusqlite::params_from_iter(values), |row| row.get::<_, String>(3))
        .expect("plan");
    rows.map(|row| row.expect("plan row")).collect()
}

fn page_plan(connection: &Connection, filter: JobMatch, order: JobOrder) -> Vec<String> {
    let query = JobQuery {
        filter,
        order,
        after: None,
        limit: 101,
    };
    let conditions = page_conditions(connection, &query)
        .expect("conditions")
        .expect("a filter that can match");
    let mut values = conditions.values.clone();
    values.push(Value::Integer(101));
    details(connection, &page::select(&conditions, order), values)
}

fn by(by: SortBy, direction: Direction) -> JobOrder {
    JobOrder { by, direction }
}

fn text(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    }
}

fn states(states: Vec<JobState>) -> JobMatch {
    JobMatch {
        states,
        ..JobMatch::default()
    }
}

fn assert_reads(plan: &[String], index: &str, is_sorted_by_index: bool) {
    assert!(
        plan.iter().any(|line| line.contains(index)),
        "{index} in {plan:?}"
    );
    let sorts = plan.iter().any(|line| line.contains("TEMP B-TREE"));
    assert_eq!(sorts, !is_sorted_by_index, "a sort in {plan:?}");
}

/// A filter and order, the index its page reads, and whether that index
/// alone orders it.
type Case = (JobMatch, JobOrder, &'static str, bool);

const BY_ID: JobOrder = JobOrder {
    by: SortBy::Id,
    direction: Direction::Ascending,
};

fn filter_cases() -> Vec<Case> {
    let newest = by(SortBy::Added, Direction::Descending);
    let paused = states(vec![JobState::Paused]);
    let two_states = states(vec![JobState::Paused, JobState::Failed]);
    let queue = JobMatch {
        queue: Some(QueueId::from_parts(1, 1)),
        ..JobMatch::default()
    };
    let since = TimeRange {
        since: Some(Timestamp(5)),
        before: None,
    };
    let added = JobMatch {
        added: since,
        ..JobMatch::default()
    };
    let size = SizeRange {
        min: Some(10),
        max: Some(20),
    };
    let sized = JobMatch {
        size,
        ..JobMatch::default()
    };
    vec![
        (paused.clone(), BY_ID, "jobs_by_state", true),
        (paused, newest, "jobs_by_state_added", true),
        (two_states, BY_ID, "jobs_by_state", false),
        (queue, BY_ID, "jobs_by_queue", true),
        (added, newest, "jobs_by_added", true),
        (sized, BY_ID, "jobs_by_size", false),
    ]
}

fn order_cases() -> Vec<Case> {
    let all = JobMatch::default;
    let by_name = by(SortBy::Name, Direction::Ascending);
    vec![
        (
            all(),
            by(SortBy::Added, Direction::Descending),
            "jobs_by_added",
            true,
        ),
        (all(), by_name, "jobs_by_name", true),
        (
            all(),
            by(SortBy::Size, Direction::Descending),
            "jobs_by_size",
            true,
        ),
        (
            all(),
            by(SortBy::State, Direction::Ascending),
            "jobs_by_state",
            true,
        ),
        (text("common"), by_name, "jobs_by_name", true),
        (text("rare"), by_name, "INTEGER PRIMARY KEY", false),
    ]
}

#[test]
fn each_filter_and_order_reads_its_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    for (filter, order, index, is_sorted_by_index) in filter_cases().into_iter().chain(order_cases()) {
        let plan = page_plan(&connection, filter.clone(), order);
        assert_reads(&plan, index, is_sorted_by_index);
        let is_exact = plan.iter().all(|line| !line.contains(&format!("{index}_")));
        assert!(is_exact, "{index} itself for {filter:?} in {plan:?}");
    }
}

#[test]
fn a_count_of_a_state_searches_its_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    let filter = states(vec![JobState::Queued]);
    let conditions = filtered(&connection, &filter, Plan::Lookup)
        .expect("conditions")
        .expect("a filter that can match");

    let sql = format!("SELECT count(*) FROM jobs{}", conditions.sql());
    let plan = details(&connection, &sql, conditions.values.clone());

    assert!(
        plan.iter()
            .any(|line| line.contains("SEARCH jobs USING INDEX jobs_by_state (state_name=?)")),
        "{plan:?}"
    );
}

//! The plans SQLite picks for the statement a page really runs, and for a
//! count: each filter and order reads its index, a page in an index's
//! order needs no sort, and filters that keep many jobs walk the order's
//! index rather than sort every job they keep.

use bw_core::ids::QueueId;
use bw_core::job::JobState;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, SizeRange, SortBy, SortKey, TimeRange,
};
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use rusqlite::Connection;
use rusqlite::types::Value;

use super::{FEW_MATCHES, Plan, filtered, page, page_conditions};
use crate::SqliteStore;

const COMMON_QUEUE: QueueId = QueueId::from_parts(1, 1);
const RARE_QUEUE: QueueId = QueueId::from_parts(1, 2);

/// Twice `FEW_MATCHES` jobs and one more: all `complete` in the common
/// queue and category and named `common`, but for ten `paused` and ten
/// `failed` ones, ten in the rare queue and category, and one named `rare`.
pub(super) fn filled(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO queues (id, name, max_active) VALUES ('{COMMON_QUEUE}', 'Common', 3), ('{RARE_QUEUE}', 'Rare', 3);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x < 2 * {FEW_MATCHES})
             INSERT INTO jobs (id, queue_id, name, input, state, created_at, total_bytes, category)
             SELECT printf('%026d', x), iif(x < 10, '{RARE_QUEUE}', '{COMMON_QUEUE}'),
                 iif(x = 0, 'rare', 'common'), 'https://example.com/',
                 CASE WHEN x < 10 THEN 'paused:user' WHEN x < 20 THEN 'failed:network' ELSE 'complete' END, x, x,
                 iif(x < 10, 'rare', 'other')
             FROM n;"
        ))
        .expect("fill");
}

/// Each line of the plan, with whether it reads for the page itself (the
/// `page` subquery) rather than for its checksums.
pub(super) fn plan(connection: &Connection, sql: &str, values: Vec<Value>) -> Vec<(String, bool)> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("explain");
    let rows = statement
        .query_map(rusqlite::params_from_iter(values), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(3)?,
            ))
        })
        .expect("plan");
    let mut in_page: Vec<i64> = Vec::new();
    let mut lines = Vec::new();
    for row in rows {
        let (id, parent, detail) = row.expect("plan row");
        let is_page = detail.contains(" page") || in_page.contains(&parent);
        if is_page {
            in_page.push(id);
        }
        lines.push((detail, is_page));
    }
    lines
}

/// The plan of the statement a page of `query` runs.
fn page_plan(connection: &Connection, query: &JobQuery) -> Vec<(String, bool)> {
    let conditions = page_conditions(connection, query)
        .expect("conditions")
        .expect("a filter that can match");
    let mut values = conditions.values.clone();
    values.push(Value::Integer(101));
    plan(connection, &page::sql(&conditions, query.order), values)
}

fn first_page(filter: JobMatch, order: JobOrder) -> JobQuery {
    JobQuery {
        filter,
        order,
        after: None,
        limit: 101,
    }
}

pub(super) fn by(by: SortBy, direction: Direction) -> JobOrder {
    JobOrder { by, direction }
}

fn text(text: &str) -> JobMatch {
    JobMatch {
        text: Some(SearchText::parse(text).expect("query within limits")),
        ..JobMatch::default()
    }
}

fn states(states: &[JobState]) -> JobMatch {
    JobMatch {
        states: states.to_vec(),
        ..JobMatch::default()
    }
}

fn category(category: &str) -> JobMatch {
    JobMatch {
        category: Some(category.to_owned()),
        ..JobMatch::default()
    }
}

fn queue(queue: QueueId) -> JobMatch {
    JobMatch {
        queue: Some(queue),
        ..JobMatch::default()
    }
}

/// The page itself reads `index` and no index whose name starts with it,
/// and sorts only when `index` does not hold the order.
pub(super) fn assert_reads(plan: &[(String, bool)], index: &str, is_sorted_by_index: bool) {
    let page: Vec<&str> = plan
        .iter()
        .filter(|line| line.1)
        .map(|line| line.0.as_str())
        .collect();
    assert!(
        page.iter().any(|line| line.contains(index)),
        "{index} in {plan:?}"
    );
    let other = format!("{index}_");
    assert!(
        page.iter().all(|line| !line.contains(&other)),
        "{index} itself in {plan:?}"
    );
    let sorts = page.iter().any(|line| line.contains("TEMP B-TREE"));
    assert_eq!(sorts, !is_sorted_by_index, "a sort in {plan:?}");
}

/// A filter and order, the index its page reads, and whether that index
/// alone orders it.
type Case = (JobMatch, JobOrder, &'static str, bool);

const ORDERS: [(SortBy, &str); 5] = [
    (SortBy::Added, "jobs_by_added"),
    (SortBy::Name, "jobs_by_name"),
    (SortBy::Size, "jobs_by_size"),
    (SortBy::State, "jobs_by_state_rank"),
    (SortBy::Checksum, "jobs_by_checksum"),
];

/// Filters that keep few jobs read their index; ones held in order by
/// their index read it in order.
fn rare_filter_cases() -> Vec<Case> {
    let newest = by(SortBy::Added, Direction::Descending);
    let id = JobOrder::default();
    let paused = states(&[JobState::Paused]);
    let two_states = states(&[JobState::Paused, JobState::Failed]);
    let added = JobMatch {
        added: TimeRange {
            since: Some(Timestamp(5)),
            before: None,
        },
        ..JobMatch::default()
    };
    let sized = JobMatch {
        size: SizeRange {
            min: Some(10),
            max: Some(20),
        },
        ..JobMatch::default()
    };
    let by_name = by(SortBy::Name, Direction::Ascending);
    vec![
        (paused.clone(), id, "jobs_by_state", true),
        (paused, newest, "jobs_by_state_added", true),
        (two_states.clone(), id, "jobs_by_state", false),
        (two_states, by_name, "jobs_by_state", false),
        (queue(RARE_QUEUE), by_name, "jobs_by_queue", false),
        (category("rare"), by_name, "jobs_by_category", false),
        (category("rare"), id, "jobs_by_category", true),
        (added, newest, "jobs_by_added", true),
        (sized, id, "jobs_by_size", false),
    ]
}

/// A common state, queue, and category, and many states, in each order:
/// each walks the order's index, or one of theirs that holds the order.
fn common_filter_cases() -> Vec<Case> {
    let complete = states(&[JobState::Complete]);
    let many_states = states(&[JobState::Complete, JobState::Paused]);
    let newest = by(SortBy::Added, Direction::Descending);
    let mut cases = vec![
        (complete.clone(), JobOrder::default(), "jobs_by_state", true),
        (complete.clone(), newest, "jobs_by_state_added", true),
        (queue(COMMON_QUEUE), JobOrder::default(), "jobs_by_queue", true),
        (category("other"), JobOrder::default(), "jobs_by_category", true),
        (many_states.clone(), newest, "jobs_by_added", true),
        (many_states, JobOrder::default(), "sqlite_autoindex_jobs_1", true),
    ];
    for (sort, index) in ORDERS {
        for direction in [Direction::Ascending, Direction::Descending] {
            let order = by(sort, direction);
            if sort != SortBy::Added {
                cases.push((complete.clone(), order, index, true));
            }
            cases.push((queue(COMMON_QUEUE), order, index, true));
            cases.push((category("other"), order, index, true));
        }
    }
    cases
}

fn order_cases() -> Vec<Case> {
    let by_name = by(SortBy::Name, Direction::Ascending);
    let mut cases: Vec<Case> = ORDERS
        .iter()
        .map(|&(sort, index)| (JobMatch::default(), by(sort, Direction::Descending), index, true))
        .collect();
    cases.push((text("common"), by_name, "jobs_by_name", true));
    cases.push((text("rare"), by_name, "INTEGER PRIMARY KEY", false));
    cases
}

#[test]
fn each_filter_and_order_reads_its_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    let cases = rare_filter_cases()
        .into_iter()
        .chain(common_filter_cases())
        .chain(order_cases());
    for (filter, order, index, is_sorted_by_index) in cases {
        let plan = page_plan(&connection, &first_page(filter, order));
        assert_reads(&plan, index, is_sorted_by_index);
    }
}

#[test]
fn a_page_after_a_cursor_searches_its_index_either_way() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    for direction in [Direction::Ascending, Direction::Descending] {
        let query = JobQuery {
            after: Some(JobCursor {
                id: "00000000000000000000001000".parse().expect("id"),
                key: SortKey::Name("common".to_owned()),
                direction,
            }),
            ..first_page(states(&[JobState::Complete]), by(SortBy::Name, direction))
        };

        let plan = page_plan(&connection, &query);

        assert_reads(&plan, "SEARCH jobs USING INDEX jobs_by_name", true);
    }
}

/// Either state index serves a count; both lead with the state.
#[test]
fn a_count_of_a_state_searches_its_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    let filter = states(&[JobState::Queued]);
    let conditions = filtered(&connection, &filter, Plan::Lookup)
        .expect("conditions")
        .expect("a filter that can match");

    let sql = format!("SELECT count(*) FROM jobs{}", conditions.sql());
    let plan = plan(&connection, &sql, conditions.values.clone());

    let is_searched = |line: &str| {
        line.starts_with("SEARCH jobs USING INDEX jobs_by_state") && line.ends_with("(state_name=?)")
    };
    assert!(plan.iter().any(|line| is_searched(&line.0)), "{plan:?}");
}

/// A common state in state order reads only that state's part of the rank
/// index, not the ranks before it.
#[test]
fn a_common_state_in_state_order_searches_its_rank() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    filled(&connection);
    for direction in [Direction::Ascending, Direction::Descending] {
        let query = first_page(states(&[JobState::Complete]), by(SortBy::State, direction));

        let plan = page_plan(&connection, &query);

        let wanted = "SEARCH jobs USING INDEX jobs_by_state_rank (state_rank=?)";
        assert_reads(&plan, wanted, true);
    }
}

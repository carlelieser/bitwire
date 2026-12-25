//! Each job any statement of the page visits calls `bw_visit`, a clause put
//! before every other.

use bw_core::job::JobState;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobQuery, SortBy, SortKey, TimeRange};
use bw_core::time::Timestamp;
use rusqlite::Connection;

use super::fixture::{COMMON_QUEUE, RARE_QUEUE, by, category, first_page, text};
use super::page;
use super::visits::Visits;
use super::walk::{WALK_BUDGET, find_with};
use crate::SqliteStore;

pub const JOBS: usize = 20_010;
pub const RARE_FROM: usize = 15_010;
const RARE_JOBS: usize = JOBS - RARE_FROM;

pub fn spread(connection: &Connection) {
    connection
        .execute_batch(&format!(
            "INSERT INTO queues (id, name, max_active) VALUES ('{COMMON_QUEUE}', 'Common', 3), ('{RARE_QUEUE}', 'Rare', 3);
             WITH RECURSIVE n(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM n WHERE x < {JOBS} - 1)
             INSERT INTO jobs (id, queue_id, name, input, state, created_at, total_bytes, category)
             SELECT printf('%026d', x), iif(x < {RARE_FROM}, '{COMMON_QUEUE}', '{RARE_QUEUE}'),
                 'common', 'https://example.com/', iif(x % 2 = 0, 'complete', 'queued'), x, x,
                 iif(x % 10 = 0, 'tenth', 'other')
             FROM n;"
        ))
        .expect("fill");
}

fn visited(connection: &Connection, query: &JobQuery) -> (Vec<usize>, usize) {
    let visits = Visits::start(connection);
    let page = find_with(connection, query, page::read);
    let visited = visits.count();
    let numbers = page
        .expect("find")
        .iter()
        .map(|sorted| sorted.job.id.to_string().parse().expect("a number"))
        .collect();
    (numbers, visited)
}

pub fn budget() -> usize {
    usize::try_from(WALK_BUDGET).expect("small")
}

pub fn first_round() -> usize {
    2 * budget()
}

pub const PROBE: usize = 2_001;

#[test]
fn matches_at_the_far_end_of_the_order_cost_the_budget_and_themselves() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let since = JOBS - 2_500;
    let recent = JobMatch {
        added: TimeRange {
            since: Some(Timestamp(i64::try_from(since).expect("small"))),
            before: None,
        },
        ..JobMatch::default()
    };

    let (page, visits) = visited(
        &connection,
        &first_page(recent, by(SortBy::Id, Direction::Ascending)),
    );

    assert_eq!(page, (since..since + 101).collect::<Vec<_>>());
    assert_eq!(visits, PROBE + first_round() + 2 * 2_500);
}

#[test]
fn matches_too_seldom_for_the_budget_are_read_from_their_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let query = JobQuery {
        limit: 1_000,
        ..first_page(category("tenth"), by(SortBy::Name, Direction::Ascending))
    };

    let (page, visits) = visited(&connection, &query);

    assert_eq!(page, (0..10_000).step_by(10).collect::<Vec<_>>());
    assert_eq!(visits, PROBE + first_round() + 2 * 2_001);
}

#[test]
fn two_common_filters_that_meet_late_cost_the_budget_and_one_index() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let both = JobMatch {
        states: vec![JobState::Complete],
        queue: Some(RARE_QUEUE),
        ..JobMatch::default()
    };

    let (page, visits) = visited(
        &connection,
        &first_page(both, by(SortBy::Name, Direction::Ascending)),
    );

    assert_eq!(page, (RARE_FROM..RARE_FROM + 202).step_by(2).collect::<Vec<_>>());
    assert_eq!(visits, 4_001 + first_round() + 2 * RARE_JOBS);
}

/// The round's range starts at the first round's last job, which SQLite
/// reads again and drops.
#[test]
fn more_matches_than_the_next_round_are_walked_to_in_it() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let older = JOBS - budget();
    let before = JobMatch {
        added: TimeRange {
            since: None,
            before: Some(Timestamp(i64::try_from(older).expect("small"))),
        },
        ..JobMatch::default()
    };

    let (page, visits) = visited(
        &connection,
        &first_page(before, by(SortBy::Size, Direction::Descending)),
    );

    assert_eq!(page, (older - 101..older).rev().collect::<Vec<_>>());
    // The second round reads the count's extra job again for its boundary,
    // and its rows are the page's 101 and the job it starts at.
    assert_eq!(visits, PROBE + first_round() + 16_001 + 16_001 + 102);
}

#[test]
fn matches_the_next_round_could_hold_are_sorted_rather_than_walked() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let newest = JobMatch {
        added: TimeRange {
            since: Some(Timestamp(i64::try_from(RARE_FROM).expect("small"))),
            before: None,
        },
        ..JobMatch::default()
    };

    let (page, visits) = visited(
        &connection,
        &first_page(newest, by(SortBy::Id, Direction::Ascending)),
    );

    assert_eq!(page, (RARE_FROM..RARE_FROM + 101).collect::<Vec<_>>());
    assert_eq!(visits, PROBE + first_round() + 2 * RARE_JOBS);
}

#[test]
fn a_search_sorts_its_matches_after_one_round() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let older = JOBS - budget();
    let searched = JobMatch {
        added: TimeRange {
            since: None,
            before: Some(Timestamp(i64::try_from(older).expect("small"))),
        },
        ..text("common")
    };

    let (page, visits) = visited(
        &connection,
        &first_page(searched, by(SortBy::Size, Direction::Descending)),
    );

    assert_eq!(page, (older - 101..older).rev().collect::<Vec<_>>());
    assert_eq!(visits, PROBE + first_round() + JOBS);
}

#[test]
fn matches_all_before_the_cursor_cost_each_statement_that_reads_them() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let oldest = JobMatch {
        added: TimeRange {
            since: None,
            before: Some(Timestamp(3_000)),
        },
        ..JobMatch::default()
    };
    let query = JobQuery {
        after: Some(JobCursor {
            id: "00000000000000000000005000".parse().expect("id"),
            key: SortKey::Id,
            direction: Direction::Ascending,
        }),
        ..first_page(oldest, by(SortBy::Id, Direction::Ascending))
    };

    let (page, visits) = visited(&connection, &query);

    assert!(page.is_empty());
    assert_eq!(visits, PROBE + first_round() + 2 * 3_000);
}

/// The queue's index holds its jobs by id, so the reads cover only the
/// queue's jobs past the cursor.
#[test]
fn a_count_and_a_sorted_read_start_at_the_cursor_where_the_index_holds_the_order() {
    let store = SqliteStore::in_memory().expect("open");
    let connection = store.connection.lock().expect("connection");
    spread(&connection);
    let old_in_common = JobMatch {
        added: TimeRange {
            since: None,
            before: Some(Timestamp(3_000)),
        },
        queue: Some(COMMON_QUEUE),
        ..JobMatch::default()
    };
    let query = JobQuery {
        after: Some(JobCursor {
            id: "00000000000000000000005000".parse().expect("id"),
            key: SortKey::Id,
            direction: Direction::Ascending,
        }),
        ..first_page(old_in_common, by(SortBy::Id, Direction::Ascending))
    };

    let (page, visits) = visited(&connection, &query);

    assert!(page.is_empty());
    assert_eq!(visits, first_round() + 2 * (RARE_FROM - 5_001));
}

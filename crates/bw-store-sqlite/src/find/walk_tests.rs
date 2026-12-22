//! How many jobs a walked page reads when its matches lie far along the
//! order, come too seldom to fill a page within the budget, or are where
//! two common filters overlap: each job any statement of the page visits
//! calls `bw_visit`, a clause put before every other.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bw_core::job::JobState;
use bw_core::ports::{Direction, JobCursor, JobMatch, JobQuery, SortBy, SortKey, TimeRange};
use bw_core::time::Timestamp;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

use super::fixture::{COMMON_QUEUE, RARE_QUEUE, by, category, first_page, text};
use super::walk::{WALK_BUDGET, find_with};
use super::page;
use crate::SqliteStore;

const JOBS: usize = 20_010;
/// Where the jobs of the rare queue start; every one after is in it.
const RARE_FROM: usize = 15_010;
/// How many jobs the rare queue holds.
const RARE_JOBS: usize = JOBS - RARE_FROM;

/// `JOBS` jobs, each added at its number and that many bytes long, named
/// alike: the even ones `complete` and the rest `queued`, every tenth in
/// the category `tenth`, and those from `RARE_FROM` on in the rare queue.
fn spread(connection: &Connection) {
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

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

/// `clauses`, with `bw_visit()` before them while this thread counts, so
/// every job a statement reads calls it.
pub fn counted(mut clauses: Vec<&str>) -> Vec<&str> {
    if COUNTING.with(Cell::get) {
        clauses.insert(0, "bw_visit()");
    }
    clauses
}

/// The page of `query`, with how many jobs all the statements it ran
/// visited: each round's boundary, its rows, the count and the sorted read.
fn visited(connection: &Connection, query: &JobQuery) -> (Vec<usize>, usize) {
    let visits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&visits);
    connection
        .create_scalar_function("bw_visit", 0, FunctionFlags::SQLITE_UTF8, move |_| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(1)
        })
        .expect("register");
    COUNTING.with(|counting| counting.set(true));
    let page = find_with(connection, query, page::read);
    COUNTING.with(|counting| counting.set(false));
    let numbers = page
        .expect("find")
        .iter()
        .map(|sorted| sorted.job.id.to_string().parse().expect("a number"))
        .collect();
    (numbers, visits.load(Ordering::Relaxed))
}

fn budget() -> usize {
    usize::try_from(WALK_BUDGET).expect("small")
}

/// What a page's first round reads: the boundary of its budget, then its
/// rows.
fn first_round() -> usize {
    2 * budget()
}

/// What the routing probe reads of the filters' index to find
/// `FEW_MATCHES` and one more of the jobs they keep.
const PROBE: usize = 2_001;

/// The last 2,500 jobs added, by id: the walk reads its budget, finds
/// none, and reads the 2,500 through the time-added index.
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

/// Every tenth job, 2,001 in all, by name a thousand to a page: the
/// budget holds 400 of them, so the page reads the category's 2,001.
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

/// The even jobs of the rare queue, which lie past the budget: the page
/// reads the budget, then one of the two filters' indexes.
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

/// The jobs added before the 16,010th, by size, largest first: they start
/// just past the first round's budget and are more than the next round
/// could read, so the page walks that round and fills in it rather than
/// sort them all. The round's range starts at the first one's last job,
/// which SQLite reads again and drops.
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
    // The count reads the next round's length and one job more, which the
    // second round then reads again for its boundary, and its rows are the
    // page's own 101 and the job it starts at.
    assert_eq!(visits, PROBE + first_round() + 16_001 + 16_001 + 102);
}

/// The 5,000 jobs added last, by id: more than the first round's budget,
/// but no more than the next round would walk, so the page reads them
/// through the time-added index rather than walk on.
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

/// The same jobs as the longer round walks, searched for a word every job
/// has: a search sorts its matches after the first round, reading each job
/// the word is in once, rather than read them all again for a second.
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

/// The 3,000 oldest jobs, by id, after a cursor past all of them: none
/// match past it. The walk reads a round and again for its rows, then the
/// count and the sorted read each read the 3,000.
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

/// The jobs of the common queue added before the 3,000th, by id, after a
/// cursor past all of them: the queue's index holds its jobs by id, so the
/// count and the sorted read each read the queue's 10,009 jobs past the
/// cursor, not the 15,010 of all of it.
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

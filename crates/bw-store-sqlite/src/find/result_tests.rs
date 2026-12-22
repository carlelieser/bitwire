//! The jobs a page reads when it walks the order's index, testing the
//! filters on each job, against the memory fake's: the agreement test's
//! history keeps too few jobs for a page to walk.

use bw_core::job::JobState;
use bw_core::ports::{
    Direction, JobCursor, JobMatch, JobOrder, JobQuery, JobRecord, QueueRecord, SortBy, StatePort, StateWrite,
};
use bw_testkit::fakes::MemoryState;
use rusqlite::Connection;

use super::fixture::{COMMON_QUEUE, RARE_QUEUE, by, category, filled, first_page, queue, states, text};
use crate::{SqliteStore, jobs};

const SORTS: [SortBy; 6] = [
    SortBy::Id,
    SortBy::Added,
    SortBy::Name,
    SortBy::Size,
    SortBy::State,
    SortBy::Checksum,
];

/// A common state, queue, and category in every order both ways, two
/// states newest first, a common state in state order, and a search.
fn walked_cases() -> Vec<(JobMatch, JobOrder)> {
    let complete = states(&[JobState::Complete]);
    let mut cases = Vec::new();
    for sort in SORTS {
        for direction in [Direction::Ascending, Direction::Descending] {
            let order = by(sort, direction);
            cases.push((complete.clone(), order));
            cases.push((queue(COMMON_QUEUE), order));
            cases.push((category("other"), order));
        }
    }
    let newest = by(SortBy::Added, Direction::Descending);
    cases.push((states(&[JobState::Complete, JobState::Paused]), newest));
    cases.push((complete.clone(), by(SortBy::State, Direction::Descending)));
    let searched = JobMatch {
        states: vec![JobState::Complete],
        ..text("common")
    };
    cases.push((searched, by(SortBy::Name, Direction::Ascending)));
    cases.push((text("common"), by(SortBy::Size, Direction::Descending)));
    cases
}

/// The memory fake holding every job of `connection`.
fn reference(connection: &mut Connection, runtime: &tokio::runtime::Runtime) -> MemoryState {
    let memory = MemoryState::default();
    let mut writes: Vec<StateWrite> = [COMMON_QUEUE, RARE_QUEUE]
        .into_iter()
        .map(|id| {
            StateWrite::PutQueue(QueueRecord {
                id,
                name: id.to_string(),
                max_active: 3,
                directory: None,
                is_paused: false,
                position: 0,
                download_limit: None,
            })
        })
        .collect();
    let stored = jobs::jobs(connection, None).expect("jobs");
    writes.extend(stored.into_iter().map(StateWrite::put_job));
    runtime.block_on(memory.commit(writes)).expect("commit");
    memory
}

fn ids(jobs: &[JobRecord]) -> Vec<String> {
    jobs.iter().map(|job| job.id.to_string()).collect()
}

#[test]
fn a_walked_page_holds_the_jobs_the_fake_reads_in_order() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime");
    let store = SqliteStore::in_memory().expect("open");
    let mut connection = store.connection.lock().expect("connection");
    filled(&connection);
    let memory = reference(&mut connection, &runtime);
    for (filter, order) in walked_cases() {
        let first = first_page(filter, order);
        let expected = runtime.block_on(memory.find_jobs(&first)).expect("find");
        let found = super::find(&connection, &first).expect("find");
        assert_eq!(ids(&found), ids(&expected), "{first:?}");
        let last = expected.last().expect("a common filter keeps jobs");
        let second = JobQuery {
            after: Some(JobCursor::after(last, order)),
            ..first
        };
        let expected = runtime.block_on(memory.find_jobs(&second)).expect("find");
        let found = super::find(&connection, &second).expect("find");
        assert_eq!(ids(&found), ids(&expected), "{second:?}");
    }
}

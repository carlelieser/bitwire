//! What a list reads: its page, of jobs or of ids alone, walks the rounds
//! a found page one past its limit walks, row for row, then its total is
//! counted; a list of ids reads only the jobs it names, and nothing of the
//! search index, even beside a search.

use bw_core::id_prefix::IdPrefix;
use bw_core::ids::JobId;
use bw_core::ports::{Direction, JobMatch, JobQuery, SortBy, TimeRange};
use bw_core::time::Timestamp;
use rusqlite::Connection;

use super::fixture::{by, category, filled, first_page, text};
use super::visits::Visits;
use super::walk::find_with;
use super::walk_tests::{JOBS, RARE_FROM, spread};
use super::{count, list_job_ids, list_jobs, page};
use crate::SqliteStore;

fn numbered(id: usize) -> JobId {
    format!("{id:026}").parse().expect("id")
}

fn ids(page: &[JobId]) -> Vec<usize> {
    page.iter()
        .map(|id| id.to_string().parse().expect("a number"))
        .collect()
}

/// A walk past its first round, one that sorts its matches from their
/// index, and a search.
fn walked() -> Vec<JobQuery> {
    let since = |at: usize| TimeRange {
        since: Some(Timestamp(i64::try_from(at).expect("small"))),
        before: None,
    };
    let recent = JobMatch {
        added: since(JOBS - 2_500),
        ..JobMatch::default()
    };
    let newest_searched = JobMatch {
        added: since(RARE_FROM),
        ..text("common")
    };
    vec![
        first_page(recent, by(SortBy::Id, Direction::Ascending)),
        first_page(category("tenth"), by(SortBy::Name, Direction::Ascending)),
        first_page(newest_searched, by(SortBy::Size, Direction::Descending)),
    ]
}

/// What the found page one past `query`'s limit and the count of its
/// filter visit, and that page's jobs.
fn found_then_counted(connection: &Connection, query: &JobQuery) -> (Vec<JobId>, usize) {
    let one_more = JobQuery {
        limit: query.limit + 1,
        ..query.clone()
    };
    let visits = Visits::start(connection);
    let found = find_with(connection, &one_more, page::read).expect("find");
    count(connection, &query.filter).expect("count");
    let jobs = found.iter().map(|sorted| sorted.job.id).collect();
    (jobs, visits.count())
}

#[test]
fn a_list_walks_as_a_found_page_one_longer_does_then_counts() {
    let store = SqliteStore::in_memory().expect("open");
    let mut connection = store.connection.lock().expect("connection");
    spread(&connection);
    for query in walked() {
        let (found, expected) = found_then_counted(&connection, &query);

        let visits = Visits::start(&connection);
        let jobs = list_jobs(&mut connection, &query).expect("list jobs");
        let jobs_visits = visits.count();
        drop(visits);
        let visits = Visits::start(&connection);
        let listed = list_job_ids(&mut connection, &query).expect("list job ids");
        let ids_visits = visits.count();

        assert_eq!((jobs_visits, ids_visits), (expected, expected), "{query:?}");
        let shown = &found[..query.limit];
        let job_ids: Vec<JobId> = jobs.items.iter().map(|job| job.id).collect();
        let listed_ids: Vec<JobId> = listed.items.iter().map(|cursor| cursor.id).collect();
        assert_eq!((ids(&job_ids), ids(&listed_ids)), (ids(shown), ids(shown)));
        assert_eq!(listed.next, listed.items.last().cloned(), "{query:?}");
        assert_eq!(jobs.next, listed.next, "{query:?}");
    }
}

/// Jobs 0, 5, and 7 and an id of no job, beside a word all but job 0
/// have, with the search index gone: any read of it would fail.
#[test]
fn a_list_of_ids_beside_a_search_reads_only_the_named_jobs() {
    let store = SqliteStore::in_memory().expect("open");
    let mut connection = store.connection.lock().expect("connection");
    filled(&connection);
    connection.execute_batch("DROP TABLE jobs_fts").expect("drop");
    let named = JobMatch {
        ids: vec![numbered(7), numbered(0), numbered(5), numbered(99_999)],
        ..text("common")
    };
    let query = first_page(named, by(SortBy::Name, Direction::Ascending));

    let visits = Visits::start(&connection);
    let jobs = list_jobs(&mut connection, &query).expect("list jobs");
    let jobs_visits = visits.count();
    drop(visits);
    let listed = list_job_ids(&mut connection, &query).expect("list job ids");

    let job_ids: Vec<JobId> = jobs.items.iter().map(|job| job.id).collect();
    let listed_ids: Vec<JobId> = listed.items.iter().map(|cursor| cursor.id).collect();
    assert_eq!((ids(&job_ids), ids(&listed_ids)), (vec![5, 7], vec![5, 7]));
    assert_eq!((jobs.next, jobs.total), (None, None));
    assert_eq!(jobs_visits, 3);
}

/// An id prefix that 100 of the 4,001 jobs start with is read as a range
/// of the primary key: each job of it is visited once by the page and
/// once by the count, and no job outside it, in any order.
#[test]
fn a_list_by_id_prefix_visits_only_the_jobs_in_its_range() {
    let store = SqliteStore::in_memory().expect("open");
    let mut connection = store.connection.lock().expect("connection");
    filled(&connection);
    let id_prefix = IdPrefix::parse("000000000000000000000012").expect("prefix");
    let filter = JobMatch {
        id_prefix: Some(id_prefix),
        ..JobMatch::default()
    };
    let wanted: Vec<usize> = (1_200..1_300).collect();

    for order in [
        by(SortBy::Id, Direction::Ascending),
        by(SortBy::Name, Direction::Descending),
    ] {
        let query = first_page(filter.clone(), order);
        let visits = Visits::start(&connection);
        let jobs = list_jobs(&mut connection, &query).expect("list jobs");
        let visited = visits.count();
        drop(visits);

        let mut found: Vec<JobId> = jobs.items.iter().map(|job| job.id).collect();
        found.sort();
        assert_eq!(ids(&found), wanted, "{order:?}");
        assert_eq!((jobs.next, jobs.total), (None, Some(100)), "{order:?}");
        assert_eq!(visited, 200, "{order:?}");
    }
}

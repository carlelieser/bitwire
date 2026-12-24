//! The keys of a live sort (A-10): arrivals, then known values, then
//! unknown ones; integer values; ties newest added, then highest id.

use bw_app::views::{LiveBy, LiveSort, Reading, View, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{Direction, JobMatch, JobRecord};

use crate::support::view_jobs::{Jobs, at_speed, job};

const BOTH: [Direction; 2] = [Direction::Ascending, Direction::Descending];

fn id(number: u64) -> JobId {
    JobId::from_parts(number, u128::from(number))
}

fn query(by: LiveBy, direction: Direction) -> ViewQuery {
    ViewQuery {
        filter: JobMatch::default(),
        sort: ViewSort::Live(LiveSort { by, direction }),
    }
}

/// Job `number`, added at `number % 7`, of `size` with `done` bytes.
fn sized(number: u64, size: Option<u64>, done: u64) -> JobRecord {
    let mut record = job(number, "job");
    record.total_bytes = size;
    record.completed_bytes = done;
    record
}

fn rows(by: LiveBy, direction: Direction, jobs: &Jobs) -> Vec<JobId> {
    let query = query(by, direction);
    View::open(query.clone(), &jobs.members(&query.filter)).rows(0, 99)
}

fn ids(numbers: &[u64]) -> Vec<JobId> {
    numbers.iter().map(|number| id(*number)).collect()
}

/// `record`, done.
fn finished(mut record: JobRecord) -> JobRecord {
    record.state = State::Complete;
    record
}

/// A size of 0 is known: none until the job completes, whole after.
#[test]
fn arrivals_lead_latest_first_and_unknown_trails_in_either_direction() {
    for (direction, known) in BOTH.into_iter().zip([[6, 3, 1, 7], [7, 1, 3, 6]]) {
        let mut jobs = Jobs::default();
        jobs.put(sized(1, Some(10), 5), Reading::default());
        jobs.put(sized(2, None, 5), Reading::default());
        jobs.put(sized(3, Some(10), 2), Reading::default());
        jobs.put(sized(6, Some(0), 0), Reading::default());
        jobs.put(finished(sized(7, Some(0), 0)), Reading::default());
        let query = query(LiveBy::Progress, direction);
        let mut view = View::open(query.clone(), &jobs.members(&query.filter));
        for (number, done) in [(4, 0), (5, 10)] {
            jobs.put(sized(number, Some(10), done), Reading::default());
            view.refresh(jobs.seen(id(number), &query.filter));
        }
        let expected = [ids(&[5, 4]), ids(&known), ids(&[2])].concat();
        assert_eq!(view.rows(0, 99), expected, "{direction:?}");
    }
}

/// Bytes past the size count as done: jobs 4 and 5 tie at the whole.
#[test]
fn progress_counts_parts_per_million_up_to_the_whole() {
    let mut jobs = Jobs::default();
    jobs.put(sized(1, Some(1_000), 333), Reading::default());
    jobs.put(sized(2, Some(3), 1), Reading::default());
    jobs.put(sized(4, Some(5), 5), Reading::default());
    jobs.put(sized(5, Some(5), 9), Reading::default());
    assert_eq!(
        rows(LiveBy::Progress, Direction::Ascending, &jobs),
        ids(&[1, 2, 5, 4])
    );
}

#[test]
fn eta_counts_whole_seconds_and_is_unknown_without_speed_size_or_bytes_left() {
    let mut jobs = Jobs::default();
    jobs.put(sized(1, Some(8), 0), at_speed(4));
    jobs.put(sized(2, Some(11), 0), at_speed(4));
    jobs.put(sized(3, Some(5), 0), at_speed(1));
    jobs.put(sized(4, Some(5), 0), Reading::default());
    jobs.put(sized(5, None, 0), at_speed(4));
    jobs.put(sized(6, Some(0), 0), at_speed(4));
    jobs.put(finished(sized(7, Some(9), 9)), at_speed(4));
    assert_eq!(
        rows(LiveBy::Eta, Direction::Ascending, &jobs),
        ids(&[2, 1, 3, 6, 5, 4, 7])
    );
    assert_eq!(
        rows(LiveBy::Eta, Direction::Descending, &jobs),
        ids(&[3, 2, 1, 6, 5, 4, 7])
    );
}

#[test]
fn speed_and_connections_count_bytes_per_second_and_connections() {
    let mut jobs = Jobs::default();
    for (number, speed, connections) in [(1, 300, 2), (2, 100, 0), (3, 200, 5)] {
        let reading = Reading {
            bytes_per_second: speed,
            connections,
        };
        jobs.put(sized(number, None, 0), reading);
    }
    assert_eq!(rows(LiveBy::Speed, Direction::Descending, &jobs), ids(&[1, 3, 2]));
    assert_eq!(
        rows(LiveBy::Connections, Direction::Descending, &jobs),
        ids(&[3, 1, 2])
    );
}

#[test]
fn ties_go_newest_added_then_highest_id_in_either_direction() {
    let mut jobs = Jobs::default();
    for number in [1, 8, 2] {
        jobs.put(sized(number, None, 0), at_speed(7));
    }
    for direction in BOTH {
        assert_eq!(
            rows(LiveBy::Speed, direction, &jobs),
            ids(&[2, 8, 1]),
            "{direction:?}"
        );
    }
}

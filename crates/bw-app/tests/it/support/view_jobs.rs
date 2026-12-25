//! Jobs for the view tests: the records a store holds, the transfer each
//! has now, and how a refresh reads one, by the store's per-row match.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use bw_app::views::{LiveBy, LiveSort, Member, Reading, Seen, View, ViewQuery, ViewSort};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, JobState, PauseReason, State};
use bw_core::ports::{Direction, JobMatch, JobOrder, JobRecord, SortBy};
use bw_core::time::Timestamp;
use bw_testkit::fakes::matches;
use serde_json::Value;

use super::active_job;

const CASES: &str = include_str!("../../../../../api/sort-cases.json");
const QUEUE: QueueId = QueueId::from_parts(5, 5);

/// The names `api/sort-cases.json` sorts, cases and accents mixed.
pub fn names() -> Vec<String> {
    let cases: Value = serde_json::from_str(CASES).expect("the file lists cases");
    let jobs = cases["jobs"].as_array().expect("jobs");
    jobs.iter()
        .map(|job| job["name"].as_str().expect("a name").to_owned())
        .collect()
}

/// A state of each kind the list tells apart, by `pick`.
pub fn state(pick: usize) -> State {
    match pick % 5 {
        0 => State::Queued,
        1 => State::Active,
        2 => State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
        3 => State::Failed(Failure {
            kind: JobErrorKind::Network,
            failed_step: None,
        }),
        _ => State::Complete,
    }
}

/// Job `number` named `name`, in the tests' queue.
pub fn job(number: u64, name: &str) -> JobRecord {
    let mut job = active_job(QUEUE);
    job.id = id(number);
    job.name = name.to_owned();
    job.state = State::Queued;
    job.created_at = Timestamp(i64::try_from(number % 7).expect("small"));
    job
}

/// Jobs `a`, `b`, `c`, … numbered from 1, queued, with speeds 1, 2, 3, ….
pub fn lettered(count: u64) -> Jobs {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        let name = char::from(b'a' + u8::try_from(number - 1).expect("few")).to_string();
        jobs.put(job(number, &name), at_speed(number));
    }
    jobs
}

/// The id of job `number`.
pub fn id(number: u64) -> JobId {
    JobId::from_parts(number, u128::from(number))
}

/// Every job, by name.
pub fn by_name() -> ViewQuery {
    let order = JobOrder {
        by: SortBy::Name,
        direction: Direction::Ascending,
    };
    ViewQuery {
        filter: JobMatch::default(),
        sort: ViewSort::Stored(order),
    }
}

/// The queued jobs, fastest first.
pub fn by_speed() -> ViewQuery {
    let live = LiveSort {
        by: LiveBy::Speed,
        direction: Direction::Descending,
    };
    let filter = JobMatch {
        states: vec![JobState::Queued],
        ..JobMatch::default()
    };
    ViewQuery {
        filter,
        sort: ViewSort::Live(live),
    }
}

/// Jobs named `000001` to `{count}`, which a view by name lists in order.
pub fn numbered(count: u64) -> Jobs {
    let mut jobs = Jobs::default();
    for number in 1..=count {
        jobs.put(job(number, &format!("{number:06}")), Reading::default());
    }
    jobs
}

/// The ids of jobs `numbers`.
pub fn span(numbers: RangeInclusive<u64>) -> Vec<JobId> {
    numbers.map(id).collect()
}

/// The view of `query` over the jobs it matches.
pub fn open(query: &ViewQuery, jobs: &Jobs) -> View {
    View::open(query.clone(), &jobs.members(&query.filter))
}

/// A transfer at `bytes_per_second` over no connection.
pub fn at_speed(bytes_per_second: u64) -> Reading {
    Reading {
        bytes_per_second,
        connections: 0,
    }
}

#[derive(Default)]
pub struct Jobs {
    records: Vec<JobRecord>,
    at: HashMap<JobId, usize>,
    readings: HashMap<JobId, Reading>,
}

impl Jobs {
    pub fn records(&self) -> &[JobRecord] {
        &self.records
    }

    pub fn put(&mut self, job: JobRecord, reading: Reading) {
        self.readings.insert(job.id, reading);
        match self.at.get(&job.id) {
            Some(at) => self.records[*at] = job,
            None => {
                self.at.insert(job.id, self.records.len());
                self.records.push(job);
            }
        }
    }

    pub fn get(&self, id: JobId) -> Option<&JobRecord> {
        self.at.get(&id).map(|at| &self.records[*at])
    }

    pub fn get_mut(&mut self, id: JobId) -> &mut JobRecord {
        &mut self.records[self.at[&id]]
    }

    pub fn remove(&mut self, id: JobId) {
        let at = self.at.remove(&id).expect("a job of the store");
        self.records.swap_remove(at);
        if let Some(moved) = self.records.get(at) {
            self.at.insert(moved.id, at);
        }
        self.readings.remove(&id);
    }

    pub fn reading(&self, id: JobId) -> Reading {
        self.readings[&id]
    }

    pub fn set_reading(&mut self, id: JobId, reading: Reading) {
        self.readings.insert(id, reading);
    }

    /// The jobs `filter` matches, as a view takes them in whole.
    pub fn members(&self, filter: &JobMatch) -> Vec<Member<'_>> {
        let found = self.records.iter().filter(|job| matches(job, filter));
        found
            .map(|job| Member {
                job,
                reading: Some(self.reading(job.id)),
            })
            .collect()
    }

    /// Job `id` as a refresh reads it now.
    pub fn seen(&self, id: JobId, filter: &JobMatch) -> Seen<'_> {
        match self.get(id) {
            None => Seen::Gone(id),
            Some(job) if matches(job, filter) => Seen::Matched(job),
            Some(job) => Seen::Unmatched(job),
        }
    }
}

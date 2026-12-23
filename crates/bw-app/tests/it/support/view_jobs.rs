//! Jobs for the view tests: the records a store holds, the live value each
//! has now, and how a refresh reads one, by the store's per-row match.

use std::collections::HashMap;

use bw_app::views::{Member, Seen};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::ports::{JobMatch, JobRecord};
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
    job.id = JobId::from_parts(number, u128::from(number));
    job.name = name.to_owned();
    job.state = State::Queued;
    job.created_at = Timestamp(i64::try_from(number % 7).expect("small"));
    job
}

#[derive(Default)]
pub struct Jobs {
    records: Vec<JobRecord>,
    at: HashMap<JobId, usize>,
    live: HashMap<JobId, u64>,
}

impl Jobs {
    pub fn records(&self) -> &[JobRecord] {
        &self.records
    }

    pub fn put(&mut self, job: JobRecord, live: u64) {
        self.live.insert(job.id, live);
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
        self.live.remove(&id);
    }

    pub fn live(&self, id: JobId) -> u64 {
        self.live[&id]
    }

    pub fn set_live(&mut self, id: JobId, live: u64) {
        self.live.insert(id, live);
    }

    /// The jobs `filter` matches, as a view takes them in whole.
    pub fn members(&self, filter: &JobMatch) -> Vec<Member<'_>> {
        let found = self.records.iter().filter(|job| matches(job, filter));
        found
            .map(|job| Member {
                job,
                live: self.live(job.id),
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

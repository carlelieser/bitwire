//! What a view must show, recomputed from the jobs over a plain list: the
//! members filtered and sorted as `job.list` sorts them, or under a live
//! sort the arrivals since it froze (latest first), then the jobs whose
//! frozen value is known in the sort's direction, then those whose value
//! was unknown; ties newest added first, then highest id.

use std::collections::HashMap;

use bw_app::views::{LiveBy, Reading, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::{Direction, JobRecord};
use bw_testkit::fakes::matches;

use super::view_jobs::Jobs;

pub struct Oracle {
    query: ViewQuery,
    /// Under a live sort: each member's value when the sort was chosen.
    frozen: HashMap<JobId, Option<u64>>,
    /// Under a live sort: the jobs that came to match since, oldest first.
    late: Vec<JobId>,
}

/// A live value as A-10 encodes it, written apart from the view's own.
fn value(by: LiveBy, job: &JobRecord, reading: Reading) -> Option<u64> {
    let speed = reading.bytes_per_second;
    let is_complete = matches!(job.state, State::Complete);
    match (by, job.total_bytes) {
        (LiveBy::Progress, Some(0)) => Some(if is_complete { 1_000_000 } else { 0 }),
        (LiveBy::Progress, Some(total)) => {
            let done = job.completed_bytes.min(total);
            Some(u64::try_from(u128::from(done) * 1_000_000 / u128::from(total)).expect("ppm"))
        }
        (LiveBy::Eta, Some(total)) => {
            let left = total.saturating_sub(job.completed_bytes);
            (left > 0 && speed > 0).then(|| left / speed)
        }
        (LiveBy::Speed, _) => Some(speed),
        (LiveBy::Connections, _) => Some(u64::from(reading.connections)),
        _ => None,
    }
}

impl Oracle {
    pub fn open(query: ViewQuery, jobs: &Jobs) -> Self {
        let mut oracle = Self {
            query: query.clone(),
            frozen: HashMap::new(),
            late: Vec::new(),
        };
        oracle.update(query, jobs);
        oracle
    }

    pub fn update(&mut self, query: ViewQuery, jobs: &Jobs) {
        self.query = query;
        self.late.clear();
        self.frozen.clear();
        let ViewSort::Live(live) = self.query.sort else {
            return;
        };
        for job in jobs
            .records()
            .iter()
            .filter(|job| matches(job, &self.query.filter))
        {
            let frozen = value(live.by, job, jobs.reading(job.id));
            self.frozen.insert(job.id, frozen);
        }
    }

    /// The frozen values: whether one is unknown, and whether two known
    /// ones are equal.
    pub fn frozen_facts(&self) -> (bool, bool) {
        let mut known: Vec<u64> = self.frozen.values().filter_map(|value| *value).collect();
        let has_unknown = known.len() < self.frozen.len();
        known.sort_unstable();
        let has_tie = known.windows(2).any(|pair| pair[0] == pair[1]);
        (has_unknown, has_tie)
    }

    /// The members in order.
    pub fn members(&self, jobs: &Jobs) -> Vec<JobId> {
        let found = jobs
            .records()
            .iter()
            .filter(|job| matches(job, &self.query.filter));
        let mut found: Vec<&JobRecord> = found.collect();
        let live = match self.query.sort {
            ViewSort::Stored(order) => {
                found.sort_by(|left, right| order.compare(left, right));
                return found.iter().map(|job| job.id).collect();
            }
            ViewSort::Live(live) => live,
        };
        let newest = |job: &&JobRecord| std::cmp::Reverse((job.created_at, job.id));
        let mut known: Vec<(u64, &JobRecord)> = Vec::new();
        let mut unknown: Vec<&JobRecord> = Vec::new();
        for job in found {
            match self.frozen.get(&job.id) {
                Some(Some(value)) => known.push((*value, job)),
                Some(None) => unknown.push(job),
                None => {}
            }
        }
        known.sort_by_key(|(_, job)| newest(job));
        known.sort_by(|(left, _), (right, _)| match live.direction {
            Direction::Ascending => left.cmp(right),
            Direction::Descending => right.cmp(left),
        });
        unknown.sort_by_key(newest);
        let late = self.late.iter().rev().copied();
        let known = known.into_iter().map(|(_, job)| job.id);
        late.chain(known)
            .chain(unknown.into_iter().map(|job| job.id))
            .collect()
    }

    /// Job `id` changed in `jobs`; returns whether it arrived under a live
    /// sort.
    pub fn observe(&mut self, id: JobId, jobs: &Jobs) -> bool {
        let is_match = jobs.get(id).is_some_and(|job| matches(job, &self.query.filter));
        if !is_match {
            self.frozen.remove(&id);
            self.late.retain(|held| *held != id);
            return false;
        }
        let is_new = !self.frozen.contains_key(&id) && !self.late.contains(&id);
        let is_arrival = is_new && matches!(self.query.sort, ViewSort::Live(_));
        if is_arrival {
            self.late.push(id);
        }
        is_arrival
    }
}

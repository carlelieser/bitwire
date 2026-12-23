//! What a view must show, recomputed from the jobs over a plain list: the
//! members filtered and sorted as `job.list` sorts them, or under a live
//! sort by the values frozen when it was chosen, newcomers first.

use std::collections::HashMap;

use bw_app::views::{ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::ports::Direction;
use bw_testkit::fakes::matches;

use super::view_jobs::Jobs;

pub struct Oracle {
    query: ViewQuery,
    /// Under a live sort: each member's value when the sort was chosen.
    frozen: HashMap<JobId, u64>,
    /// Under a live sort: the jobs that came to match since, oldest first.
    late: Vec<JobId>,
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
        let found = jobs
            .records()
            .iter()
            .filter(|job| matches(job, &self.query.filter));
        self.frozen = found.map(|job| (job.id, jobs.live(job.id))).collect();
        self.late.clear();
    }

    /// The members in order.
    pub fn members(&self, jobs: &Jobs) -> Vec<JobId> {
        let mut found: Vec<_> = jobs
            .records()
            .iter()
            .filter(|job| matches(job, &self.query.filter))
            .collect();
        let live = match self.query.sort {
            ViewSort::Stored(order) => {
                found.sort_by(|left, right| order.compare(left, right));
                return found.iter().map(|job| job.id).collect();
            }
            ViewSort::Live(live) => live,
        };
        found.retain(|job| self.frozen.contains_key(&job.id));
        found.sort_by(|left, right| {
            let at = |id: JobId| (self.frozen[&id], id);
            let ascending = at(left.id).cmp(&at(right.id));
            match live.direction {
                Direction::Ascending => ascending,
                Direction::Descending => ascending.reverse(),
            }
        });
        let late = self.late.iter().rev().copied();
        late.chain(found.iter().map(|job| job.id)).collect()
    }

    /// Job `id` changed in `jobs`.
    pub fn observe(&mut self, id: JobId, jobs: &Jobs) {
        let is_match = jobs.get(id).is_some_and(|job| matches(job, &self.query.filter));
        if !is_match {
            self.frozen.remove(&id);
            self.late.retain(|held| *held != id);
            return;
        }
        let is_new = !self.frozen.contains_key(&id) && !self.late.contains(&id);
        if is_new && matches!(self.query.sort, ViewSort::Live(_)) {
            self.late.push(id);
        }
    }
}

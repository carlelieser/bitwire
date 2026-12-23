//! What a view must show, recomputed from the jobs over plain lists: the
//! members filtered and sorted as `job.list` sorts them, and the selected
//! jobs that no longer match, in the order they stopped matching.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use bw_app::views::{SelectError, SelectOp, Target, Totals, ViewQuery, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::JobState;
use bw_core::ports::Direction;
use bw_testkit::fakes::matches;

use super::view_jobs::Jobs;

pub struct Oracle {
    pub query: ViewQuery,
    /// Under a live sort: each member's value when the sort was chosen.
    frozen: HashMap<JobId, u64>,
    /// Under a live sort: the jobs that came to match since, oldest first.
    late: Vec<JobId>,
    pub outside: Vec<JobId>,
    pub selected: HashSet<JobId>,
}

impl Oracle {
    pub fn open(query: ViewQuery, jobs: &Jobs) -> Self {
        let mut oracle = Self {
            query,
            frozen: HashMap::new(),
            late: Vec::new(),
            outside: Vec::new(),
            selected: HashSet::new(),
        };
        oracle.freeze(jobs);
        oracle
    }

    fn freeze(&mut self, jobs: &Jobs) {
        let found = jobs.records().iter().filter(|job| matches(job, &self.query.filter));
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
        match self.query.sort {
            ViewSort::Stored(order) => found.sort_by(|left, right| order.compare(left, right)),
            ViewSort::Live(live) => {
                found.retain(|job| self.frozen.contains_key(&job.id));
                found.sort_by(|left, right| {
                    let at = |id: JobId| (self.frozen[&id], id);
                    directed(live.direction, at(left.id).cmp(&at(right.id)))
                });
                let late = self.late.iter().rev().copied();
                return late.chain(found.iter().map(|job| job.id)).collect();
            }
        }
        found.iter().map(|job| job.id).collect()
    }

    /// Outside rows, then members.
    pub fn shown(&self, jobs: &Jobs) -> Vec<JobId> {
        self.outside.iter().copied().chain(self.members(jobs)).collect()
    }

    /// Job `id` changed in `jobs`.
    pub fn observe(&mut self, id: JobId, jobs: &Jobs) {
        let job = jobs.get(id);
        let is_match = job.is_some_and(|job| matches(job, &self.query.filter));
        if job.is_none() {
            self.selected.remove(&id);
        }
        let is_left = !is_match && self.selected.contains(&id);
        if !is_left {
            self.outside.retain(|held| *held != id);
        } else if !self.outside.contains(&id) {
            self.outside.push(id);
        }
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

    pub fn update(&mut self, query: ViewQuery, jobs: &Jobs) {
        let shown = self.shown(jobs);
        self.query = query;
        self.freeze(jobs);
        self.outside = shown
            .into_iter()
            .filter(|id| self.selected.contains(id))
            .filter(|id| jobs.get(*id).is_some_and(|job| !matches(job, &self.query.filter)))
            .collect();
    }

    pub fn select(&mut self, op: SelectOp, target: &Target, jobs: &Jobs) -> Result<(), SelectError> {
        let shown = self.shown(jobs);
        let rows: Vec<JobId> = match target {
            Target::Ids(ids) if ids.is_empty() || ids.len() > 1_000 => {
                return Err(SelectError::IdCount(ids.len()));
            }
            Target::Ids(ids) => ids.iter().filter(|id| shown.contains(id)).copied().collect(),
            Target::Range { from, to } => range(&shown, *from, *to)?,
            Target::All => self.members(jobs),
            Target::None => Vec::new(),
        };
        let rows: HashSet<JobId> = rows.into_iter().collect();
        self.selected = match op {
            SelectOp::Set => rows,
            SelectOp::Add => self.selected.union(&rows).copied().collect(),
            SelectOp::Remove => self.selected.difference(&rows).copied().collect(),
            SelectOp::Toggle => self.selected.symmetric_difference(&rows).copied().collect(),
        };
        self.outside.retain(|id| self.selected.contains(id));
        Ok(())
    }

    pub fn totals(&self, jobs: &Jobs) -> Totals {
        let chosen: Vec<_> = self.selected.iter().map(|id| jobs.get(*id).expect("held")).collect();
        let sizes: Option<Vec<u64>> = chosen.iter().map(|job| job.total_bytes).collect();
        let mut states: Vec<(JobState, u64)> = Vec::new();
        let mut kinds: Vec<JobState> = chosen.iter().map(|job| JobState::from(job.state)).collect();
        kinds.sort_by_key(|state| state.rank());
        for state in kinds {
            match states.last_mut() {
                Some((last, count)) if *last == state => *count += 1,
                _ => states.push((state, 1)),
            }
        }
        let count = chosen.len() as u64;
        let outside_count = self.outside.len() as u64;
        Totals {
            count,
            match_count: count - outside_count,
            outside_count,
            total_bytes: sizes.map(|sizes| sizes.iter().sum()),
            completed_bytes: chosen.iter().map(|job| job.completed_bytes).sum(),
            states,
        }
    }
}

fn range(shown: &[JobId], from: JobId, to: JobId) -> Result<Vec<JobId>, SelectError> {
    let at = |id: JobId| shown.iter().position(|held| *held == id).ok_or(SelectError::NotInView(id));
    let (start, end) = (at(from)?, at(to)?);
    Ok(shown[start.min(end)..=start.max(end)].to_vec())
}

fn directed(direction: Direction, ascending: Ordering) -> Ordering {
    match direction {
        Direction::Ascending => ascending,
        Direction::Descending => ascending.reverse(),
    }
}

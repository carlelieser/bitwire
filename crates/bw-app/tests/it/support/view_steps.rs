//! The model's steps (A-1 "Test strategy", A-1.1 T1-d). Each returns the
//! name it is counted under, and whether it did what it names.

use bw_app::views::{SelectOp, Target, ViewSort};
use bw_core::ids::JobId;
use bw_core::job::JobState;

use super::view_jobs::state;
use super::view_model::Model;

const OPS: [SelectOp; 4] = [SelectOp::Set, SelectOp::Add, SelectOp::Remove, SelectOp::Toggle];
const STEPS: usize = 14;

impl Model {
    /// One random step, then the check.
    pub fn step(&mut self) {
        let (name, is_done) = self.random_step();
        if is_done {
            self.count(&name);
        }
        self.check(&name);
    }

    fn random_step(&mut self) -> (String, bool) {
        let kind = self.rng.usize(..STEPS);
        if kind == 13 {
            for _ in 0..self.rng.usize(2..6) {
                let kind = self.rng.usize(..7);
                self.change_job(kind);
            }
            return ("burst".to_owned(), true);
        }
        match kind {
            0..7 => self.change_job(kind),
            7 => self.query(),
            8 => self.select(),
            9 => self.window(),
            10 => self.leave_selected(),
            11 => self.deselect_outside(),
            _ => self.range_across_outside(),
        }
    }

    /// A change to one job, then its refresh.
    fn change_job(&mut self, kind: usize) -> (String, bool) {
        if kind == 0 {
            self.add();
            return ("add".to_owned(), true);
        }
        let Some(id) = self.random_job() else {
            return ("empty".to_owned(), false);
        };
        let is_done = match kind {
            1 => self.remove(id),
            2 => self.edit(id, |model, job| job.name = model.name()),
            3 => self.edit(id, |model, job| job.state = state(model.rng.usize(..))),
            4 => self.size_known(id),
            5 => self.reorder(id),
            _ => self.progress(id),
        };
        let names = ["add", "remove", "rename", "state", "size", "reorder", "progress"];
        (names[kind].to_owned(), is_done)
    }

    fn remove(&mut self, id: JobId) -> bool {
        self.jobs.remove(id);
        self.refresh(id);
        if self.rng.bool() {
            self.count("refresh twice");
            self.refresh(id);
        }
        true
    }

    fn edit(&mut self, id: JobId, change: impl Fn(&mut Self, &mut bw_core::ports::JobRecord)) -> bool {
        let mut record = self.jobs.get(id).expect("a job").clone();
        change(self, &mut record);
        *self.jobs.get_mut(id) = record;
        self.refresh(id);
        if self.rng.bool() {
            self.count("refresh twice");
            self.refresh(id);
        }
        true
    }

    fn size_known(&mut self, id: JobId) -> bool {
        let is_unknown = self.jobs.get(id).expect("a job").total_bytes.is_none();
        let size = self.rng.u64(0..50);
        self.edit(id, |_, job| job.total_bytes = Some(size));
        is_unknown
    }

    /// `job.move`: the job takes a place, and every job at or below it
    /// moves down one.
    fn reorder(&mut self, id: JobId) -> bool {
        let place = self.rng.i64(0..20);
        let below: Vec<JobId> = self.jobs.records().iter().filter(|job| job.position >= place).map(|job| job.id).collect();
        for other in below {
            self.jobs.get_mut(other).position += 1;
            self.refresh(other);
        }
        self.edit(id, |_, job| job.position = place)
    }

    fn progress(&mut self, id: JobId) -> bool {
        let live = self.rng.u64(0..8);
        self.jobs.set_live(id, live);
        let done = self.rng.u64(0..10);
        self.edit(id, |_, job| job.completed_bytes += done);
        matches!(self.view.query().sort, ViewSort::Live(_))
    }

    /// A new query, or the same one again.
    fn query(&mut self) -> (String, bool) {
        let query = if self.rng.u8(..4) == 0 { self.view.query().clone() } else { self.random_query() };
        let is_same = query == *self.view.query();
        let is_live = matches!(query.sort, ViewSort::Live(_));
        let members = self.jobs.members(&query.filter);
        let is_updated = self.view.update(query.clone(), &members);
        assert_eq!(is_updated, !is_same || is_live, "seed {}, an update changes only what it must", self.seed());
        if is_updated {
            self.oracle.update(query, &self.jobs);
        }
        let name = match (is_same, is_live) {
            (true, true) => "same live query",
            (true, false) => "same stored query",
            _ => "query",
        };
        (name.to_owned(), true)
    }

    fn select(&mut self) -> (String, bool) {
        let op = OPS[self.rng.usize(..OPS.len())];
        let (kind, target) = self.target();
        let name = format!("select {op:?} {kind}");
        (name, self.apply_select(op, &target))
    }

    /// Selects in the view and the oracle; both refuse or neither.
    pub fn apply_select(&mut self, op: SelectOp, target: &Target) -> bool {
        let expected = self.oracle.select(op, target, &self.jobs);
        let got = self.view.select(op, target).map(|_| ());
        assert_eq!(got, expected, "seed {}, select {op:?} {target:?}", self.seed());
        got.is_ok()
    }

    fn target(&mut self) -> (&'static str, Target) {
        let shown = self.shown();
        match self.rng.u8(..4) {
            0 => {
                let count = [0, 1001, 1, 2, 3, 5][self.rng.usize(..6)];
                let ids = (0..count).filter_map(|_| self.random_job()).collect();
                ("ids", Target::Ids(ids))
            }
            1 => {
                let ends = (self.pick(&shown), self.random_job());
                let Some((from, to)) = ends.0.zip(ends.1) else {
                    return ("none", Target::None);
                };
                ("range", Target::Range { from, to })
            }
            2 => ("all", Target::All),
            _ => ("none", Target::None),
        }
    }

    fn window(&mut self) -> (String, bool) {
        let shown = self.shown();
        let offset = self.rng.usize(..=shown.len());
        let count = self.rng.usize(1..=500);
        let end = shown.len().min(offset + count);
        let at = format!("seed {}, window {offset}+{count}", self.seed());
        assert_eq!(self.view.rows(offset, count), shown[offset..end], "{at}");
        ("window".to_owned(), true)
    }

    /// A selected member stops matching.
    fn leave_selected(&mut self) -> (String, bool) {
        let members = self.oracle.members(&self.jobs);
        let chosen: Vec<JobId> = members.into_iter().filter(|id| self.oracle.selected.contains(id)).collect();
        let Some(id) = self.pick(&chosen) else {
            return ("leave selected".to_owned(), false);
        };
        let states = self.view.query().filter.states.clone();
        let other = (0..5).map(state).find(|each| !states.contains(&JobState::from(*each)));
        match other {
            Some(other) if !states.is_empty() => self.edit(id, |_, job| job.state = other),
            _ => self.edit(id, |_, job| job.name = "zz".to_owned()),
        };
        let is_left = self.oracle.outside.contains(&id);
        ("leave selected".to_owned(), is_left)
    }

    fn deselect_outside(&mut self) -> (String, bool) {
        let outside = self.oracle.outside.clone();
        let Some(id) = self.pick(&outside) else {
            return ("deselect outside".to_owned(), false);
        };
        let is_done = self.apply_select(SelectOp::Remove, &Target::Ids(vec![id]));
        ("deselect outside".to_owned(), is_done)
    }

    fn range_across_outside(&mut self) -> (String, bool) {
        let outside = self.oracle.outside.clone();
        let members = self.oracle.members(&self.jobs);
        let Some((from, to)) = self.pick(&outside).zip(self.pick(&members)) else {
            return ("range across outside".to_owned(), false);
        };
        let op = OPS[self.rng.usize(..OPS.len())];
        let is_done = self.apply_select(op, &Target::Range { from: to, to: from });
        ("range across outside".to_owned(), is_done)
    }
}

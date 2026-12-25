//! The model's steps (A-1 "Test strategy"). Each returns the name it is
//! counted under, and whether it did what it names.

use bw_app::views::{LiveBy, MAX_OPS, ViewSort};
use bw_core::ids::JobId;
use bw_core::ports::JobRecord;

use super::view_jobs::state;
use super::view_model::Model;
use super::view_replica::FLOOD;

const KINDS: usize = 11;
const CHANGES: [&str; 7] = ["add", "remove", "rename", "state", "size", "reorder", "progress"];

impl Model {
    /// One random step, then the check.
    pub fn step(&mut self) {
        let (name, is_done) = self.random_step();
        if is_done {
            self.count(name);
        }
        self.check(name);
    }

    fn random_step(&mut self) -> (&'static str, bool) {
        let kind = self.rng.usize(..KINDS);
        match kind {
            0..7 => self.change_job(kind),
            7 => self.query(),
            8 => self.window(),
            9 if self.rng.u8(..8) == 0 => self.flood(),
            _ => {
                for _ in 0..self.rng.usize(2..6) {
                    let kind = self.rng.usize(..CHANGES.len());
                    self.change_job(kind);
                }
                ("burst", true)
            }
        }
    }

    /// A change to one job, then its refresh.
    fn change_job(&mut self, kind: usize) -> (&'static str, bool) {
        if kind == 0 {
            self.add();
            return (CHANGES[0], true);
        }
        let Some(id) = self.random_job() else {
            return ("empty", false);
        };
        let is_done = match kind {
            1 => self.remove(id),
            2 => self.edit(id, |model, job| job.name = model.name()),
            3 => self.edit(id, |model, job| job.state = state(model.rng.usize(..))),
            4 => self.size_known(id),
            5 => self.reorder(id),
            _ => self.progress(id),
        };
        (CHANGES[kind], is_done)
    }

    fn remove(&mut self, id: JobId) -> bool {
        self.jobs.remove(id);
        self.refresh_maybe_twice(id);
        true
    }

    fn edit(&mut self, id: JobId, change: impl Fn(&mut Self, &mut JobRecord)) -> bool {
        let mut record = self.jobs.get(id).expect("a job").clone();
        change(self, &mut record);
        *self.jobs.get_mut(id) = record;
        self.refresh_maybe_twice(id);
        true
    }

    /// Refreshing applies the job as it is now, so a second refresh of
    /// the same read must change nothing.
    fn refresh_maybe_twice(&mut self, id: JobId) {
        self.refresh(id);
        if self.rng.bool() {
            self.count("refresh twice");
            self.refresh(id);
        }
    }

    fn size_known(&mut self, id: JobId) -> bool {
        let is_unknown = self.jobs.get(id).expect("a job").total_bytes.is_none();
        let size = self.size();
        self.edit(id, |_, job| job.total_bytes = Some(size));
        is_unknown
    }

    /// `job.move`: the job takes a place, and every job at or below it
    /// moves down one.
    fn reorder(&mut self, id: JobId) -> bool {
        let place = self.rng.i64(0..20);
        let records = self.jobs.records().iter();
        let below: Vec<JobId> = records
            .filter(|job| job.position >= place)
            .map(|job| job.id)
            .collect();
        for other in below {
            self.jobs.get_mut(other).position += 1;
            self.refresh(other);
        }
        self.edit(id, |_, job| job.position = place)
    }

    /// The job's transfer and bytes done change.
    fn progress(&mut self, id: JobId) -> bool {
        let reading = self.reading();
        self.jobs.set_reading(id, reading);
        let done = self.rng.u64(0..10);
        self.edit(id, |_, job| job.completed_bytes += done);
        matches!(self.view.query().sort, ViewSort::Live(_))
    }

    /// A new query, or the same one again.
    fn query(&mut self) -> (&'static str, bool) {
        let query = if self.rng.u8(..4) == 0 {
            self.view.query().clone()
        } else {
            self.random_query()
        };
        let is_same = query == *self.view.query();
        let is_live = matches!(query.sort, ViewSort::Live(_));
        let members = self.jobs.members(&query.filter);
        let is_updated = self.view.update(query.clone(), &members);
        let seed = self.seed();
        assert_eq!(
            is_updated,
            !is_same || is_live,
            "seed {seed}, an update changes only what it must"
        );
        if is_updated {
            self.oracle.update(query, &self.jobs);
        }
        if is_live {
            self.count_freeze();
        }
        let name = match (is_same, is_live) {
            (true, true) => "same live query",
            (true, false) => "same stored query",
            _ => "query",
        };
        (name, true)
    }

    fn count_freeze(&mut self) {
        self.count("live freeze");
        let ViewSort::Live(live) = self.view.query().sort else {
            unreachable!("a freeze is of a live sort");
        };
        let filter = &self.view.query().filter;
        let members = self.jobs.members(filter);
        let has_zero = members.iter().any(|member| member.job.total_bytes == Some(0));
        let has_done = members.iter().any(|member| {
            let is_done = member
                .job
                .total_bytes
                .is_some_and(|size| member.job.completed_bytes >= size);
            is_done && member.reading.is_some_and(|reading| reading.bytes_per_second > 0)
        });
        if has_zero && live.by == LiveBy::Progress {
            self.count("zero size at freeze");
        }
        if has_done && live.by == LiveBy::Eta {
            self.count("nothing left at freeze");
        }
        let (has_unknown, has_tie) = self.oracle.frozen_facts();
        if has_unknown {
            self.count("unknown at freeze");
        }
        if has_tie {
            self.count("tie at freeze");
        }
    }

    /// Reads a window, and makes it the one the view tells changes in.
    fn window(&mut self) -> (&'static str, bool) {
        let shown = self.shown();
        let offset = self.rng.usize(..=shown.len());
        let count = self.rng.usize(1..=500);
        let end = shown.len().min(offset + count);
        let at = format!("seed {}, window {offset}+{count}", self.seed());
        assert_eq!(self.view.rows(offset, count), shown[offset..end], "{at}");
        if self.rng.bool() {
            let kind = self.rng.usize(..CHANGES.len());
            self.change_job(kind);
        }
        let count = self.rng.usize(1..=20);
        self.set_window(offset, count);
        ("window", true)
    }

    /// A shown job leaves and comes back until one batch holds more than
    /// `MAX_OPS` ops.
    fn flood(&mut self) -> (&'static str, bool) {
        let shown = self.shown();
        if shown.is_empty() {
            return ("empty", false);
        }
        let id = shown[self.rng.usize(..shown.len())];
        let record = self.jobs.get(id).expect("a job").clone();
        let reading = self.jobs.reading(id);
        for _ in 0..=MAX_OPS / 2 {
            self.jobs.remove(id);
            self.relay(id);
            self.jobs.put(record.clone(), reading);
            self.relay(id);
        }
        (FLOOD, true)
    }
}

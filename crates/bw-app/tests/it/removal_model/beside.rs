//! Scenes of a call made beside a removal or a restore held at a gate: a
//! stop, a restore of the removal moving its files, and an update of a job
//! the removal surely has marked.

use std::time::Duration;

use bw_app::{Data, Removal};
use bw_core::ids::JobId;
use bw_core::job::State;

use super::calls::Kind;
use super::draws::Scene;
use super::fence::Gate;
use super::invariants::STOP_BOUND;
use super::rng::Draw;
use super::steps::{DATA, Step};
use super::taken::Outcome;

impl Scene<'_> {
    /// A stop while a removal or a restore runs and only calls to the disk
    /// wait at gates, which the stop waits for only till its bound: with
    /// the store free, each call must answer by then.
    pub fn stop_beside_restore(&self) -> Option<Step> {
        let oracle = self.oracle;
        let is_running = !oracle.restoring.is_empty() || !oracle.removing.is_empty();
        let is_disk_held = !self.world.gates.held().is_empty();
        (is_running && is_disk_held && self.world.gates.is_store_quiet()).then(|| self.stop_or_past())
    }

    /// A stop while a restore waits to bring a file back from the Trash, or
    /// such a restore of a removal open with files in the Trash.
    pub fn stop_untrashing(&self) -> Option<Step> {
        let oracle = self.oracle;
        let is_untrashing = self.world.gates.held().contains(&Gate::Untrash);
        if !oracle.restoring.is_empty() && is_untrashing && self.world.gates.is_store_quiet() {
            return Some(self.stop_or_past());
        }
        let now = self.world.clock.elapsed();
        let is_trashed = |one: &&super::taken::Taken| one.outcome == Outcome::Restorable { is_trashed: true };
        let trashed = oracle
            .taken
            .iter()
            .filter(is_trashed)
            .filter(|one| super::oracle::is_held(one));
        let mut open =
            trashed.filter_map(|one| one.undo.filter(|undo| oracle.undos.is_surely_open(*undo, now)));
        open.next().map(|undo| Step::Restore {
            undo,
            hold: Some(Gate::Untrash),
            is_untrash_refused: false,
        })
    }

    /// A stop while a removal halts a transfer that waits to hash its part,
    /// or such a removal, or a link let finish with its hashing held.
    pub fn stop_halting(&self, draw: &mut Draw) -> Option<Step> {
        let oracle = self.oracle;
        let hashing = |job: &bw_core::ports::JobRecord| {
            let part = oracle
                .rows
                .part(job.id)
                .map(|part| super::spec::path_in(job, part));
            part.is_some_and(|part| oracle.held_parts.contains(&("read_at", part)))
        };
        let named = oracle.removing.values().flat_map(|removing| removing.ids.iter());
        let mut named = named.filter_map(|id| oracle.rows.get(*id));
        if named.any(hashing) && self.world.gates.is_store_quiet() {
            return Some(self.stop_or_past());
        }
        if let Some(job) = draw.pick(&self.listed(hashing)) {
            return Some(Step::Remove {
                ids: vec![*job],
                removal: Removal {
                    data: Data::Keep,
                    expect: None,
                },
                into: None,
                hold: None,
            });
        }
        let active = self.listed(|job| job.state == State::Active);
        let made: Vec<JobId> = active
            .into_iter()
            .filter(|id| self.world.link_of(*id).is_some())
            .collect();
        Some(Step::Finish {
            job: *draw.pick(&made)?,
            hold: Some(Gate::Hash),
        })
    }

    /// A stop, or the clock to just past the bound of one running.
    fn stop_or_past(&self) -> Step {
        let is_stopping = self.oracle.kinds.values().any(|kind| matches!(kind, Kind::Stop));
        let began = self.oracle.stop_began.filter(|_| is_stopping);
        let now = self.world.clock.elapsed();
        match began.map(|began| began + STOP_BOUND).filter(|until| now < *until) {
            Some(until) => Step::Advance(until - now + Duration::from_secs(1)),
            None => Step::Stop,
        }
    }

    /// The clock to just past a stop's bound while the stop runs, or a
    /// second stop, which returns with the first.
    pub fn past_stop_bound(&self, draw: &mut Draw) -> Option<Step> {
        let is_stopping = self.oracle.kinds.values().any(|kind| matches!(kind, Kind::Stop));
        let began = self.oracle.stop_began.filter(|_| is_stopping)?;
        if draw.chance(1, 3) {
            return Some(Step::Stop);
        }
        let until = began + STOP_BOUND;
        let now = self.world.clock.elapsed();
        (now < until).then(|| Step::Advance(until - now + Duration::from_secs(1)))
    }

    /// A restore of a removal whose batch still moves its files, or such
    /// a removal: a finished job into a removal open, its trash held.
    pub fn restore_while_moving(&self, draw: &mut Draw) -> Option<Step> {
        let is_trash_held = self.world.gates.held().contains(&Gate::Trash);
        let moving = self.oracle.removing.values().filter_map(|removing| removing.into);
        if let Some(undo) = moving.into_iter().find(|_| is_trash_held) {
            return Some(Step::Restore {
                undo,
                hold: None,
                is_untrash_refused: false,
            });
        }
        let now = self.world.clock.elapsed();
        let open: Vec<_> = self
            .oracle
            .undos
            .ids()
            .into_iter()
            .filter(|undo| self.oracle.undos.is_surely_open(*undo, now))
            .collect();
        let undo = *draw.pick(&open)?;
        let complete = self.listed(|job| job.state == State::Complete);
        Some(Step::Remove {
            ids: vec![*draw.pick(&complete)?],
            removal: Removal {
                data: Data::Delete,
                expect: None,
            },
            into: Some(undo),
            hold: Some(Gate::Trash),
        })
    }

    /// A removal of a running job with a job queued behind it, its part's
    /// deletion held, so the slot is free while the batch deals with data.
    pub fn remove_running(&self, draw: &mut Draw) -> Option<Step> {
        let rows = &self.oracle.rows;
        let is_lined = |job: &bw_core::ports::JobRecord| {
            let mut jobs = rows.jobs.values();
            jobs.any(|one| one.queue == job.queue && one.state == State::Queued)
        };
        let running = self.listed(|job| job.state == State::Active && is_lined(job));
        Some(Step::Remove {
            ids: vec![*draw.pick(&running)?],
            removal: Removal {
                data: Data::Delete,
                expect: None,
            },
            into: None,
            hold: Some(Gate::Discard),
        })
    }

    /// An update of a job a removal holds at its read, after its mark, or
    /// such a removal. No transfer reads a job that does not run, and no
    /// other call runs, so the read held is the removal's.
    pub fn update_marked(&self, draw: &mut Draw) -> Option<Step> {
        let is_still =
            |state: State| matches!(state, State::Complete | State::Failed(_) | State::Paused { .. });
        let held = self.world.gates.held();
        let kinds = &self.oracle.kinds;
        let removal = kinds.values().find_map(|kind| match kind {
            Kind::Remove { ids, .. } => Some(ids),
            _ => None,
        });
        let oracle = self.oracle;
        let is_alone = kinds.len() == 1 && oracle.removing.len() == 1 && oracle.restoring.is_empty();
        let marked = removal.filter(|_| is_alone).and_then(|ids| {
            let is_read_held = |id: &&JobId| held.contains(&Gate::ReadOf(**id));
            ids.iter().find(is_read_held).copied()
        });
        let is_marked = |id: JobId| self.oracle.rows.get(id).is_some_and(|job| is_still(job.state));
        if let Some(job) = marked.filter(|id| is_marked(*id)) {
            return Some(Step::Update { job, is_marked: true });
        }
        let still = self.listed(|job| is_still(job.state));
        let job = *draw.pick(&still)?;
        Some(Step::Remove {
            ids: vec![job],
            removal: Removal {
                data: DATA[draw.below(DATA.len())],
                expect: None,
            },
            into: None,
            hold: Some(Gate::ReadOf(job)),
        })
    }
}

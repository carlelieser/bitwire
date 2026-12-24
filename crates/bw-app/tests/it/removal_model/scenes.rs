//! Draws that steer a sequence into the scenes a fix is for: each draws
//! only when the world holds what its scene needs.

use std::time::Duration;

use bw_app::{Group, Removal};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::JobRecord;

use super::draws::Scene;
use super::fence::Gate;
use super::oracle::is_held;
use super::rng::Draw;
use super::spec;
use super::steps::{DATA, Step};
use super::store::Refusal;
use super::taken::Taken;
use super::world::RETRY;

impl Scene<'_> {
    /// The `which`th scene's step, when the world holds what it needs.
    pub fn scene(&self, which: usize, draw: &mut Draw) -> Option<Step> {
        match which {
            0 => self.remove_finishing(draw),
            1 => self.pause_beside(draw),
            2 => self.add_again_dropped(draw),
            3 => self.remove_waiting(draw),
            4 => self.retry_while_marked(),
            5 => self.remove_refused(draw),
            6 => self.stop_beside_restore(),
            7 => self.restore_while_moving(draw),
            8 => self.update_marked(draw),
            9 => self.finish_before_a_line(draw),
            10 => self.resume_part(draw),
            11 => self.past_stop_bound(draw),
            12 => self.remove_running(draw),
            13 => self.stop_untrashing(),
            14 => self.stop_halting(draw),
            _ => self.clear_refused(draw),
        }
    }

    /// A removal of a waiting job, held as it reads the job it marked, which
    /// it gives back half the time as not finished.
    fn remove_waiting(&self, draw: &mut Draw) -> Option<Step> {
        let waiting = self.listed(|job| job.state == State::Waiting);
        let job = *draw.pick(&waiting)?;
        let expect = draw.chance(1, 2).then_some(Group::Finished);
        let data = DATA[draw.below(DATA.len())];
        Some(Step::Remove {
            ids: vec![job],
            removal: Removal { data, expect },
            into: None,
            hold: Some(Gate::ReadOf(job)),
        })
    }

    /// The clock past every retry while a removal holds a waiting job it
    /// marked, so its retry falls due under the mark.
    fn retry_while_marked(&self) -> Option<Step> {
        let named = self
            .oracle
            .removing
            .values()
            .flat_map(|removing| removing.ids.iter());
        let mut named = named.filter_map(|id| self.oracle.rows.get(*id));
        let is_waiting = named.any(|job| job.state == State::Waiting);
        let is_held = !self.world.gates.held().is_empty();
        (is_waiting && is_held).then_some(Step::Advance(RETRY + Duration::from_secs(1)))
    }

    /// A removal of a running job whose removal the store refuses, or the
    /// refusal of one, so the job stays and runs on as it was.
    fn remove_refused(&self, draw: &mut Draw) -> Option<Step> {
        let refusal = *self.world.store.refusal.lock().expect("refusal");
        if let Some(Refusal::RemovalOf(job)) = refusal.filter(|_| draw.chance(2, 3)) {
            let data = DATA[draw.below(DATA.len())];
            let removal = Removal { data, expect: None };
            let ids = vec![job];
            return self.oracle.rows.has(job).then_some(Step::Remove {
                ids,
                removal,
                into: None,
                hold: None,
            });
        }
        let running = self.listed(|job| spec::holds_slot(job.state));
        draw.pick(&running)
            .map(|job| Step::Refuse(Refusal::RemovalOf(*job)))
    }

    /// A finished job removed to the Trash while the store refuses to
    /// clear what it owed, its name taken again by a new job, which a
    /// removal that keeps its file may take in turn, then a crash: the
    /// start must leave both the listed file and the kept one.
    fn clear_refused(&self, draw: &mut Draw) -> Option<Step> {
        let refusal = *self.world.store.refusal.lock().expect("refusal");
        let Some(Refusal::ClearOnly(job)) = refusal else {
            let done = self.listed(|job| job.state == State::Complete);
            let known = done.into_iter().filter(|id| self.world.link_of(*id).is_some());
            let job = draw.pick(&known.collect::<Vec<_>>()).copied()?;
            return Some(Step::Refuse(Refusal::ClearOnly(job)));
        };
        if self.oracle.rows.has(job) {
            return Some(removing(job, bw_app::Data::Delete));
        }
        let one = self.oracle.taken.iter().rev().find(|one| one.id() == job)?;
        // Undo brings it back while it still owes the work the store kept.
        if let Some(undo) = one.undo.filter(|_| is_held(one) && draw.chance(1, 3)) {
            let (hold, is_untrash_refused) = (None, false);
            return Some(Step::Restore {
                undo,
                hold,
                is_untrash_refused,
            });
        }
        self.name_taken_again(job, &one.record.name, draw)
    }

    /// A new job on the name `job` had, finished, then removed with its
    /// file kept, or a crash.
    fn name_taken_again(&self, job: JobId, name: &str, draw: &mut Draw) -> Option<Step> {
        let again = self.listed(|other| other.name == name);
        // A job added again under a new id has no link of its own to finish.
        let is_finishable = |other: JobId| self.world.link_of(other).is_some();
        match (again.first(), draw.chance(1, 2)) {
            (None, _) if self.oracle.taken.last().is_some_and(|one| one.id() != job) => Some(Step::Crash),
            (None, _) => Some(Step::AddAgain(job)),
            (Some(other), _)
                if self.oracle.rows.get(*other)?.state != State::Complete && is_finishable(*other) =>
            {
                Some(Step::Finish {
                    job: *other,
                    hold: None,
                })
            }
            (Some(other), true) => Some(removing(*other, bw_app::Data::Keep)),
            (Some(_), false) => Some(Step::Crash),
        }
    }

    /// The listed jobs `is_wanted` picks, in a fixed order.
    pub fn listed(&self, is_wanted: impl Fn(&JobRecord) -> bool) -> Vec<JobId> {
        let mut ids: Vec<JobId> = self
            .oracle
            .rows
            .jobs
            .values()
            .filter(|job| is_wanted(job))
            .map(|job| job.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// A removal of a job verifying or placing its file and of the jobs
    /// queued first in its queue, so a slot that frees while the batch
    /// waits for the file must pass over them to the next.
    fn remove_finishing(&self, draw: &mut Draw) -> Option<Step> {
        let finishing = self.finishing()?;
        // Often one only, so a job queued behind it is left to start.
        let first = self
            .queued_first(finishing)
            .into_iter()
            .take(1 + draw.below(3) / 2);
        let ids = std::iter::once(finishing).chain(first).collect();
        let data = DATA[draw.below(DATA.len())];
        Some(Step::Remove {
            ids,
            removal: Removal { data, expect: None },
            into: None,
            hold: None,
        })
    }

    /// A running job of a queue with a line behind it lets its link finish,
    /// held as it places its file: the scene a removal of it and of the
    /// first in line, then a pause beside them, play out from.
    fn finish_before_a_line(&self, draw: &mut Draw) -> Option<Step> {
        let rows = &self.oracle.rows;
        let is_lined = |job: &JobRecord| {
            let queued = rows
                .jobs
                .values()
                .filter(|one| one.queue == job.queue && one.state == State::Queued);
            queued.count() >= 2
        };
        let running = self.listed(|job| job.state == State::Active && is_lined(job));
        let made = running.into_iter().filter(|id| self.world.link_of(*id).is_some());
        let job = *draw.pick(&made.collect::<Vec<_>>())?;
        Some(Step::Finish {
            job,
            hold: Some(Gate::Finalize),
        })
    }

    /// A resume of a paused job with bytes on disk, whose check of its part
    /// the disk refuses half the time.
    fn resume_part(&self, draw: &mut Draw) -> Option<Step> {
        let paused = self.listed(|job| matches!(job.state, State::Paused { .. }) && job.completed_bytes > 0);
        let job = *draw.pick(&paused)?;
        Some(match draw.chance(1, 2) {
            true => Step::FailNext("part_size"),
            false => Step::Resume(job),
        })
    }

    /// A pause of a job running beside one a removal waits for as it
    /// places its file, so a slot frees while the removal's marks stand.
    fn pause_beside(&self, draw: &mut Draw) -> Option<Step> {
        let (oracle, rows) = (self.oracle, &self.oracle.rows);
        let named = oracle
            .removing
            .values()
            .flat_map(|removing| removing.ids.iter().copied());
        let placing = named.filter(|id| oracle.is_placing(*id));
        let queues: Vec<_> = placing
            .filter_map(|id| rows.get(id).map(|job| job.queue))
            .collect();
        let is_beside = |job: &&bw_core::ports::JobRecord| {
            let is_running = spec::holds_slot(job.state) && !oracle.is_placing(job.id);
            is_running && queues.contains(&job.queue)
        };
        let mut beside: Vec<JobId> = rows.jobs.values().filter(is_beside).map(|job| job.id).collect();
        beside.sort_unstable();
        draw.pick(&beside).copied().map(Step::Pause)
    }

    /// An add of the link of a job a dropped call took into a removal of its
    /// own, whose name its Undo holds, as nothing can name that removal.
    fn add_again_dropped(&self, draw: &mut Draw) -> Option<Step> {
        let oracle = self.oracle;
        let is_dropped = |one: &&Taken| {
            let calls = one.options.iter().map(|(call, _)| oracle.removing.get(call));
            one.is_own_removal
                && calls
                    .into_iter()
                    .all(|call| call.is_some_and(|call| call.is_dropped))
        };
        let held = oracle.taken.iter().filter(|one| is_held(one));
        let ids = held.filter(is_dropped).map(|one| one.id());
        // Only the model's own jobs have a link it knows.
        let ids: Vec<JobId> = ids.filter(|id| self.world.link_of(*id).is_some()).collect();
        draw.pick(&ids).copied().map(Step::AddAgain)
    }

    /// A job verifying or placing its file, which a removal aims at often.
    pub fn finishing(&self) -> Option<JobId> {
        let is_verifying = |id: JobId| {
            self.oracle
                .rows
                .get(id)
                .is_some_and(|job| job.state == State::Verifying)
        };
        let made = self.world.made().into_iter().map(|(id, _)| id);
        made.into_iter()
            .find(|id| self.oracle.is_placing(*id) || is_verifying(*id))
    }

    /// The queued jobs of `job`'s queue, first in line first.
    fn queued_first(&self, job: JobId) -> Vec<JobId> {
        let rows = &self.oracle.rows;
        let Some(queue) = rows.get(job).map(|job| job.queue) else {
            return Vec::new();
        };
        let mut queued: Vec<_> = rows
            .jobs
            .values()
            .filter(|one| one.queue == queue && one.state == State::Queued)
            .map(|one| (one.position, one.id))
            .collect();
        queued.sort_unstable();
        queued.into_iter().map(|(_, id)| id).collect()
    }
}

/// A removal of `job` alone, with `data`, held nowhere.
fn removing(job: JobId, data: bw_app::Data) -> Step {
    let removal = Removal { data, expect: None };
    Step::Remove {
        ids: vec![job],
        removal,
        into: None,
        hold: None,
    }
}

//! Drawing the next step from what the world and the model hold now.

use std::time::Duration;

use bw_app::{Group, Removal};
use bw_core::ids::{JobId, RemovalId};
use bw_core::job::State;

use super::fence::Gate;
use super::oracle::Oracle;
use super::rng::Draw;
use super::steps::{DATA, Step};
use super::store::Refusal;
use super::world::{RETRY, World};

const ADVANCES: [u64; 7] = [1, 2, 5, 20, 31, 45, 61];
/// Each failing operation once, the Trash, whose refusals a removal
/// reports, three times.
const FAILING: [&str; 8] = [
    "trash",
    "trash",
    "trash",
    "restore",
    "discard",
    "prepare",
    "finalize",
    "part_size",
];

/// What the next step is drawn from.
pub struct Scene<'a> {
    pub world: &'a World,
    pub oracle: &'a Oracle,
    pub has_calls: bool,
}

impl Scene<'_> {
    pub fn draw(&self, draw: &mut Draw) -> Step {
        if self.world.engine().is_none() {
            return self.while_down(draw);
        }
        loop {
            // The last two draw only in the scenes they need, so weigh more.
            let weights = [14, 8, 3, 3, 4, 3, 6, 2, 2, 2, 5, 3, 3, 8, 6, 2, 1, 2, 10, 20];
            if let Some(step) = self.pick(draw.weighted(&weights), draw) {
                return step;
            }
        }
    }

    fn pick(&self, which: usize, draw: &mut Draw) -> Option<Step> {
        Some(match which {
            0 => self.remove(draw),
            1 => self.restore(draw)?,
            2 => Step::Hold(self.gate(draw)),
            3 => self.refusal(draw),
            4 => Step::FailNext(FAILING[draw.below(FAILING.len())]),
            5 if self.has_calls => Step::DropCall(draw.below(8)),
            5 => return None,
            6 => self.finish(draw),
            7 => Step::FailNextOpen(self.made(draw)),
            8 => Step::Pause(self.made(draw)),
            9 => Step::Resume(self.made(draw)),
            10 => Step::PauseAll,
            11 => Step::AddAgain(self.made(draw)),
            12 => Step::Clips(draw.chance(1, 2)),
            13 => Step::Release,
            14 => advance(draw),
            15 => self.to_window_end(draw)?,
            16 => Step::Stop,
            17 => Step::Crash,
            18 => self.remove_finishing(draw)?,
            _ => self.pause_beside(draw)?,
        })
    }

    fn while_down(&self, draw: &mut Draw) -> Step {
        match draw.weighted(&[6, 2, 1]) {
            0 => Step::Restart,
            1 => advance(draw),
            _ => Step::Finish {
                job: self.made(draw),
                hold: None,
            },
        }
    }

    /// One of the jobs the model made, on the list or not.
    fn made(&self, draw: &mut Draw) -> JobId {
        let made = self.world.made();
        made[draw.below(made.len())].0
    }

    fn remove(&self, draw: &mut Draw) -> Step {
        let count = 1 + draw.below(6);
        let mut ids: Vec<JobId> = (0..count).map(|_| self.made(draw)).collect();
        if let Some(id) = self.finishing().filter(|_| draw.chance(1, 2)) {
            ids[0] = id;
        }
        if draw.chance(1, 6) {
            ids.push(ids[0]);
        }
        let data = DATA[draw.below(DATA.len())];
        let state = self.oracle.rows.get(ids[0]).map(|job| job.state);
        let expect = match draw.below(6) {
            0..=2 => None,
            pick => Some(group(state == Some(State::Complete), pick >= 4)),
        };
        let into = self.undo(draw).filter(|_| draw.chance(1, 4));
        let hold = match draw.below(8) {
            0 | 1 => Some(Gate::ReadOf(ids[draw.below(ids.len())])),
            2 => Some(Gate::Trash),
            3 => Some(Gate::Discard),
            4 => Some(Gate::AfterRemoval),
            _ => None,
        };
        Step::Remove {
            ids,
            removal: Removal { data, expect },
            into,
            hold,
        }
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
            let is_running = super::spec::holds_slot(job.state) && !oracle.is_placing(job.id);
            is_running && queues.contains(&job.queue)
        };
        let mut beside: Vec<JobId> = rows.jobs.values().filter(is_beside).map(|job| job.id).collect();
        beside.sort_unstable();
        draw.pick(&beside).copied().map(Step::Pause)
    }

    fn undo(&self, draw: &mut Draw) -> Option<RemovalId> {
        let undos = self.oracle.undos.ids();
        draw.pick(&undos).copied()
    }

    fn restore(&self, draw: &mut Draw) -> Option<Step> {
        let undo = self.undo(draw)?;
        let hold = match draw.below(5) {
            0 | 1 => Some(Gate::Untrash),
            2 => Some(Gate::Queues),
            _ => None,
        };
        let is_untrash_refused = draw.chance(1, 3);
        Some(Step::Restore {
            undo,
            hold,
            is_untrash_refused,
        })
    }

    /// A job verifying or placing its file, which a removal aims at often.
    fn finishing(&self) -> Option<JobId> {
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

    /// A job's link finishes; often with its verify or its finalize held,
    /// so a removal meets the job verifying or placing its file.
    fn finish(&self, draw: &mut Draw) -> Step {
        let job = self.made(draw);
        let hold = match draw.below(7) {
            0 => Some(Gate::ReadOf(job)),
            1 | 2 => Some(Gate::Hash),
            3 | 4 => Some(Gate::Finalize),
            _ => None,
        };
        Step::Finish { job, hold }
    }

    fn gate(&self, draw: &mut Draw) -> Gate {
        match draw.below(4) {
            0 | 1 => Gate::Finalize,
            2 => Gate::ReadOf(self.made(draw)),
            _ => Gate::AfterRemoval,
        }
    }

    fn refusal(&self, draw: &mut Draw) -> Step {
        let is_refusing = self.world.store.refusal.lock().expect("refusal").is_some();
        if is_refusing && draw.chance(2, 3) {
            return Step::AcceptCommits;
        }
        let job = self.made(draw);
        Step::Refuse(match draw.chance(1, 2) {
            true => Refusal::RemovalOf(job),
            false => Refusal::TransferOf(job),
        })
    }

    /// Moves the clock to exactly when a removal's window closes.
    fn to_window_end(&self, draw: &mut Draw) -> Option<Step> {
        let now = self.world.clock.elapsed();
        let undo = self.oracle.undos.get(self.undo(draw)?)?;
        let until = undo.until.filter(|until| *until > now && undo.uses == 0)?;
        Some(Step::Advance(until - now))
    }
}

fn advance(draw: &mut Draw) -> Step {
    match draw.chance(1, 8) {
        true => Step::Advance(RETRY + Duration::from_secs(1)),
        false => Step::Advance(Duration::from_secs(ADVANCES[draw.below(ADVANCES.len())])),
    }
}

/// The group a removal confirms for a job, or the other one.
pub fn group(is_complete: bool, is_other: bool) -> Group {
    match is_complete != is_other {
        true => Group::Finished,
        false => Group::Unfinished,
    }
}

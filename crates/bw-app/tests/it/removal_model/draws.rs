//! Drawing the next step from what the world and the model hold now.

use std::time::Duration;

use bw_app::Removal;
use bw_core::ids::JobId;
use bw_core::job::State;

use super::calls::Calls;
use super::oracle::Oracle;
use super::rng::Draw;
use super::steps::{DATA, Gates, Hold, Step, group};
use super::world::World;

const ADVANCES: [u64; 6] = [1, 5, 20, 31, 45, 61];

/// What the next step is drawn from.
pub struct Scene<'a> {
    pub world: &'a World,
    pub oracle: &'a Oracle,
    pub calls: &'a Calls,
    pub gates: &'a Gates,
}

impl Scene<'_> {
    pub fn draw(&self, draw: &mut Draw) -> Step {
        if self.gates.is_stopping {
            return self.after_stop(draw);
        }
        loop {
            let weights = [14, 8, 3, 3, 3, 6, 2, 3, 3, 3, 8, 6, 1];
            let step = match draw.weighted(&weights) {
                0 => Some(self.remove(draw)),
                1 => self.restore(draw),
                2 => Some(self.store_step(draw)),
                3 => Some(Step::FailNext(if draw.chance(1, 2) {
                    "trash"
                } else {
                    "discard"
                })),
                4 => (!self.calls.is_empty()).then(|| Step::DropCall(draw.below(8))),
                5 => Some(Step::Finish(self.made(draw))),
                6 => Some(Step::FailNextOpen(self.made(draw))),
                7 => Some(Step::Pause(self.made(draw))),
                8 => Some(Step::Resume(self.made(draw))),
                9 => Some(Step::AddAgain(self.made(draw))),
                10 => Some(Step::Release),
                11 => Some(advance(draw)),
                _ => Some(Step::Stop),
            };
            if let Some(step) = step {
                return step;
            }
        }
    }

    fn after_stop(&self, draw: &mut Draw) -> Step {
        match draw.weighted(&[4, 3, 2, 1]) {
            0 => Step::Release,
            1 => advance(draw),
            2 => Step::Finish(self.made(draw)),
            _ => Step::DropCall(draw.below(8)),
        }
    }

    /// One of the jobs the model made, on the list or not.
    fn made(&self, draw: &mut Draw) -> JobId {
        self.world.jobs[draw.below(self.world.jobs.len())].0
    }

    fn is_complete(&self, job: JobId) -> bool {
        let state = self.oracle.shadow.get(&job).copied();
        state == Some(State::Complete)
    }

    fn remove(&self, draw: &mut Draw) -> Step {
        let mut ids: Vec<JobId> = (0..=draw.below(3)).map(|_| self.made(draw)).collect();
        if draw.chance(1, 6) {
            ids.push(ids[0]);
        }
        if !self.world.fillers.is_empty() && draw.chance(1, 3) {
            ids.extend(&self.world.fillers);
        }
        let data = DATA[draw.below(DATA.len())];
        let expect = match draw.below(6) {
            0..=2 => None,
            pick => Some(group(self.is_complete(ids[0]), pick == 5)),
        };
        let into = draw
            .chance(1, 4)
            .then(|| draw.pick(&self.oracle.undos).map(|undo| undo.id))
            .flatten();
        Step::Remove {
            hold: self.hold_for_removal(draw, &ids),
            ids,
            removal: Removal { data, expect },
            into,
        }
    }

    fn hold_for_removal(&self, draw: &mut Draw, ids: &[JobId]) -> Hold {
        match draw.below(6) {
            0 | 1 if !self.gates.is_read_held => Hold::ReadOf(*draw.pick(ids).expect("an id")),
            2 if !self.gates.is_trash_held => Hold::Trash,
            _ => Hold::Nothing,
        }
    }

    fn restore(&self, draw: &mut Draw) -> Option<Step> {
        let undo = draw.pick(&self.oracle.undos)?.id;
        let hold = match draw.below(3) {
            0 if !self.gates.is_untrash_held => Hold::Untrash,
            1 if !self.gates.is_read_held => Hold::Queues,
            _ => Hold::Nothing,
        };
        Some(Step::Restore {
            undo,
            hold,
            expected: None,
        })
    }

    fn store_step(&self, draw: &mut Draw) -> Step {
        if self.gates.is_refusing {
            return Step::AcceptCommits;
        }
        let filler = draw.pick(&self.world.fillers).copied();
        let job = match filler {
            Some(filler) if draw.chance(1, 3) => filler,
            _ => self.made(draw),
        };
        Step::RefuseCommitsOf(job)
    }
}

fn advance(draw: &mut Draw) -> Step {
    Step::Advance(Duration::from_secs(ADVANCES[draw.below(ADVANCES.len())]))
}

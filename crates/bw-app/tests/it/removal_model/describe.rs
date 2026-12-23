//! A step as a failure lists it: jobs by the order the model made them
//! (`j0`), the finished jobs a large world starts with as one count, and
//! removals by the order they appeared (`u0`).

use std::fmt::Write;

use bw_core::ids::{JobId, RemovalId};

use super::steps::{Hold, Step};
use super::world::World;

#[derive(Default)]
pub struct Names {
    undos: Vec<RemovalId>,
}

impl Names {
    pub fn step(&mut self, world: &World, step: &Step) -> String {
        match step {
            Step::Remove {
                ids,
                removal,
                into,
                hold,
            } => {
                let into = into.map(|undo| self.undo(undo));
                let (ids, hold) = (jobs(world, ids), self.hold(world, *hold));
                format!(
                    "Remove {ids} {:?} expect {:?} into {into:?} hold {hold}",
                    removal.data, removal.expect
                )
            }
            Step::Restore { undo, hold, .. } => {
                let hold = self.hold(world, *hold);
                format!("Restore {} hold {hold}", self.undo(*undo))
            }
            Step::RefuseCommitsOf(job) => format!("RefuseCommitsOf {}", job_name(world, *job)),
            Step::Finish(job) => format!("Finish {}", job_name(world, *job)),
            Step::FailNextOpen(job) => format!("FailNextOpen {}", job_name(world, *job)),
            Step::Pause(job) => format!("Pause {}", job_name(world, *job)),
            Step::Resume(job) => format!("Resume {}", job_name(world, *job)),
            Step::AddAgain(job) => format!("AddAgain {}", job_name(world, *job)),
            other => format!("{other:?}"),
        }
    }

    fn undo(&mut self, undo: RemovalId) -> String {
        let index = self
            .undos
            .iter()
            .position(|known| *known == undo)
            .unwrap_or_else(|| {
                self.undos.push(undo);
                self.undos.len() - 1
            });
        format!("u{index}")
    }

    fn hold(&self, world: &World, hold: Hold) -> String {
        match hold {
            Hold::ReadOf(job) => format!("read of {}", job_name(world, job)),
            other => format!("{other:?}"),
        }
    }
}

pub fn job_name(world: &World, job: JobId) -> String {
    if let Some(index) = world.jobs.iter().position(|(id, _)| *id == job) {
        return format!("j{index}");
    }
    match world.fillers.iter().position(|id| *id == job) {
        Some(index) => format!("f{index}"),
        None => job.to_string(),
    }
}

fn jobs(world: &World, ids: &[JobId]) -> String {
    let mut listed = String::from("[");
    let fillers = ids.iter().filter(|id| world.fillers.contains(id)).count();
    for id in ids.iter().filter(|id| !world.fillers.contains(id)) {
        let _ = write!(listed, "{} ", job_name(world, *id));
    }
    if fillers > 0 {
        let _ = write!(listed, "+{fillers} finished");
    }
    listed.push(']');
    listed
}

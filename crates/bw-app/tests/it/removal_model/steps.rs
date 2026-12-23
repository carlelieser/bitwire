//! The steps a sequence draws, and what each does to the world.

use std::time::Duration;

use bw_app::{AddJob, Data, Group, Removal};
use bw_core::ids::{JobId, RemovalId};
use bw_core::locator::Locator;
use bw_core::ports::StateWrite;

use super::calls::{Calls, Expected, Kind, Reply};
use super::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Nothing,
    /// The next read of this job's record waits.
    ReadOf(JobId),
    /// The next move to the Trash waits.
    Trash,
    /// The next file back from the Trash waits.
    Untrash,
    /// The next read of the queues waits, as each batch of a restore
    /// starts with one.
    Queues,
}

#[derive(Clone, Debug)]
pub enum Step {
    Remove {
        ids: Vec<JobId>,
        removal: Removal,
        into: Option<RemovalId>,
        hold: Hold,
    },
    Restore {
        undo: RemovalId,
        hold: Hold,
        expected: Option<Expected>,
    },
    RefuseCommitsOf(JobId),
    AcceptCommits,
    /// `trash` or `discard` fails once.
    FailNext(&'static str),
    DropCall(usize),
    Finish(JobId),
    FailNextOpen(JobId),
    Pause(JobId),
    Resume(JobId),
    AddAgain(JobId),
    Release,
    Advance(Duration),
    Stop,
}

/// The gates the model has closed.
#[derive(Debug, Default)]
pub struct Gates {
    pub is_read_held: bool,
    pub is_trash_held: bool,
    pub is_untrash_held: bool,
    pub is_refusing: bool,
    /// The store refused since the last call ended, so the scheduler may
    /// not have looked again.
    pub has_refused: bool,
    pub is_stopping: bool,
}

impl Gates {
    fn close(&mut self, world: &World, hold: Hold) {
        match hold {
            Hold::Nothing => {}
            Hold::ReadOf(job) => {
                world.port.hold_next_read_of(job);
                self.is_read_held = true;
            }
            Hold::Trash => {
                world.storage.hold_next_trash();
                self.is_trash_held = true;
            }
            Hold::Untrash => {
                world.storage.hold_next_restore();
                self.is_untrash_held = true;
            }
            Hold::Queues => {
                world.port.hold_next_queues_read();
                self.is_read_held = true;
            }
        }
    }

    fn open_all(&mut self, world: &World) {
        world.port.release();
        world.storage.release_trash();
        world.storage.release_restore();
        self.is_read_held = false;
        self.is_trash_held = false;
        self.is_untrash_held = false;
    }
}

/// Carries out `step`; engine calls run on tasks of their own.
pub fn apply(world: &World, calls: &mut Calls, gates: &mut Gates, step: &Step) {
    match step {
        Step::Remove { .. } | Step::Restore { .. } => call(world, calls, gates, step),
        Step::Pause(_) | Step::Resume(_) | Step::AddAgain(_) | Step::Stop => {
            person(world, calls, gates, step)
        }
        Step::RefuseCommitsOf(job) => {
            let job = *job;
            // The removal's and the restore's commits, not the transfer's.
            let touches = move |write: &StateWrite| match write {
                StateWrite::PutLog { job: id, .. } | StateWrite::DeleteJob(id) => *id == job,
                _ => false,
            };
            world.port.refuse_batches_with(touches);
            gates.is_refusing = true;
            gates.has_refused = true;
        }
        Step::AcceptCommits => {
            world.port.accept_batches();
            gates.is_refusing = false;
        }
        Step::FailNext(operation) => world.storage.fail_next(operation),
        Step::DropCall(index) => calls.drop_one(*index),
        Step::Finish(job) => world.protocol.finish(&world.link_of(*job)),
        Step::FailNextOpen(job) => world.protocol.fail_next_open(&world.link_of(*job)),
        Step::Release => gates.open_all(world),
        Step::Advance(by) => world.clock.advance(*by),
    }
}

fn call(world: &World, calls: &mut Calls, gates: &mut Gates, step: &Step) {
    let engine = world.engine.clone();
    match step.clone() {
        Step::Remove {
            ids,
            removal,
            into,
            hold,
        } => {
            gates.close(world, hold);
            let kind = Kind::Remove {
                ids: ids.clone(),
                data: removal.data,
                into,
            };
            let work =
                async move { Reply::Removed(Box::new(engine.remove_jobs_into(&ids, removal, into).await)) };
            calls.spawn(kind, work);
        }
        Step::Restore { undo, hold, expected } => {
            gates.close(world, hold);
            let kind = Kind::Restore { undo, expected };
            calls.spawn(kind, async move {
                Reply::Restored(Box::new(engine.restore(undo).await))
            });
        }
        _ => unreachable!("a call step"),
    }
}

fn person(world: &World, calls: &mut Calls, gates: &mut Gates, step: &Step) {
    let engine = world.engine.clone();
    match step.clone() {
        Step::Pause(job) => {
            let work = async move { Reply::Paused(engine.pause_jobs(&[job]).await) };
            calls.spawn(Kind::Pause, work);
        }
        Step::Resume(job) => {
            let work = async move { Reply::Resumed(engine.resume_jobs(&[job]).await) };
            calls.spawn(Kind::Resume, work);
        }
        Step::AddAgain(job) => {
            let link = world.link_of(job);
            let add = AddJob {
                input: Locator::parse(&link).expect("link"),
                directory: None,
                queue: None,
            };
            let work = async move { Reply::Added(Box::new(engine.add(add).await)) };
            calls.spawn(Kind::Add { link }, work);
        }
        Step::Stop => {
            gates.is_stopping = true;
            let work = async move {
                engine.stop().await;
                Reply::Stopped
            };
            calls.spawn(Kind::Stop, work);
        }
        _ => unreachable!("a person's step"),
    }
}

/// The group a removal confirms for a job in `state`, or the other one.
pub fn group(is_complete: bool, is_other: bool) -> Group {
    match is_complete != is_other {
        true => Group::Finished,
        false => Group::Unfinished,
    }
}

pub const DATA: [Data; 3] = [Data::KeepFinished, Data::Keep, Data::Delete];

//! The steps a sequence draws, and what each does to the world. Engine
//! calls run on tasks of their own; the rest change the world at once.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use bw_app::{AddJob, Data, Engine, Removal};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::{JobId, RemovalId};
use bw_core::locator::Locator;
use bw_core::ports::StorageErrorKind;

use super::calls::{Calls, Kind, Reply};
use super::fence::Gate;
use super::oracle::Oracle;
use super::store::Refusal;
use super::world::{self, World};

#[derive(Clone, Debug)]
pub enum Step {
    Remove {
        ids: Vec<JobId>,
        removal: Removal,
        into: Option<RemovalId>,
        hold: Option<Gate>,
    },
    Restore {
        undo: RemovalId,
        hold: Option<Gate>,
        /// The disk refuses the restore's first move out of the Trash.
        is_untrash_refused: bool,
    },
    Hold(Gate),
    Refuse(Refusal),
    AcceptCommits,
    /// The disk refuses its next call of this kind.
    FailNext(&'static str),
    /// The next part a discard asks for is gone, as when the person deleted it.
    PartGone,
    DropCall(usize),
    /// Lets the job's link finish, holding the gate first: its verify's
    /// read of the job, or its finalize.
    Finish {
        job: JobId,
        hold: Option<Gate>,
    },
    FailNextOpen(JobId),
    Pause(JobId),
    Resume(JobId),
    /// An update to a category no one has, of a job a removal surely has
    /// marked when `is_marked`.
    Update {
        job: JobId,
        is_marked: bool,
    },
    PauseAll,
    AddAgain(JobId),
    /// Adds the user category for `.mp4` files, or drops it.
    Clips(bool),
    Release,
    Advance(Duration),
    Stop,
    Crash,
    Restart,
}

pub const DATA: [Data; 3] = [Data::KeepFinished, Data::Keep, Data::Delete];

type Work = Pin<Box<dyn Future<Output = Reply> + Send>>;

/// Carries out `step`; each call it makes is known to `oracle` before it runs.
pub async fn apply(world: &World, (calls, oracle): (&mut Calls, &mut Oracle), step: &Step) {
    let Some(engine) = world.engine() else {
        return restart(world, step).await;
    };
    let hold = match step {
        Step::Remove { hold, .. } | Step::Restore { hold, .. } => *hold,
        _ => None,
    };
    hold.into_iter().for_each(|gate| world.gates.arm(gate));
    if let Step::Restore {
        is_untrash_refused: true,
        ..
    } = step
    {
        world.storage().fail_next("restore");
    }
    match call_of(world, engine, step) {
        Some((kind, work)) => {
            let n = calls.spawn(kind.clone(), &world.ledger, work);
            oracle.kinds.insert(n, kind);
        }
        None => change(world, (calls, oracle), step),
    }
}

/// The call `step` makes, if it makes one.
fn call_of(world: &World, engine: Engine, step: &Step) -> Option<(Kind, Work)> {
    let call: (Kind, Work) = match step.clone() {
        Step::Remove {
            ids, removal, into, ..
        } => remove(engine, ids, (removal, into)),
        Step::Restore { undo, .. } => (
            Kind::Restore(undo),
            Box::pin(async move { Reply::Restored(Box::new(engine.restore(undo).await)) }),
        ),
        Step::Pause(job) => (
            Kind::Pause,
            Box::pin(async move {
                drop(engine.pause_jobs(&[job]).await);
                Reply::Paused
            }),
        ),
        Step::Resume(job) => (
            Kind::Resume(job),
            Box::pin(async move {
                drop(engine.resume_jobs(&[job]).await);
                Reply::Resumed
            }),
        ),
        Step::Update { job, is_marked } => update(engine, job, is_marked),
        Step::PauseAll => (
            Kind::PauseAll,
            Box::pin(async move { Reply::PausedAll(engine.pause_all().await) }),
        ),
        Step::AddAgain(job) => add_again(world, engine, job),
        Step::Clips(is_on) => {
            let patch = clips(is_on);
            let work = async move { Reply::Patched(engine.patch_settings(&patch).await.map(|_| ())) };
            (Kind::Clips(is_on), Box::pin(work))
        }
        Step::Stop => stop(world, engine),
        _ => return None,
    };
    Some(call)
}

fn remove(engine: Engine, ids: Vec<JobId>, (removal, into): (Removal, Option<RemovalId>)) -> (Kind, Work) {
    let kind = Kind::Remove {
        ids: ids.clone(),
        data: removal.data,
        expect: removal.expect,
        into,
    };
    let work = async move { Reply::Removed(Box::new(engine.remove_jobs_into(&ids, removal, into).await)) };
    (kind, Box::pin(work))
}

/// A stop, after which the process touches neither the store nor the disk.
fn stop(world: &World, engine: Engine) -> (Kind, Work) {
    let fence = world.fence().expect("a process");
    let work = async move {
        engine.stop().await;
        fence.stop();
        Reply::Stopped
    };
    (Kind::Stop, Box::pin(work))
}

fn add_again(world: &World, engine: Engine, job: JobId) -> (Kind, Work) {
    let link = world.link_of(job).expect("a job the model made");
    let add = AddJob {
        input: Locator::parse(&link).expect("link"),
        directory: None,
        queue: None,
    };
    (
        Kind::Add(link),
        Box::pin(async move { Reply::Added(Box::new(engine.add(add).await)) }),
    )
}

/// The steps that change the world without a call.
fn change(world: &World, (calls, oracle): (&mut Calls, &mut Oracle), step: &Step) {
    match step {
        Step::Hold(gate) => world.gates.arm(*gate),
        Step::Refuse(refusal) => *world.store.refusal.lock().expect("refusal") = Some(*refusal),
        Step::AcceptCommits => *world.store.refusal.lock().expect("refusal") = None,
        Step::FailNext(operation) => world.storage().fail_next(operation),
        Step::PartGone => world
            .storage()
            .fail_next_with("discard", StorageErrorKind::NotFound),
        Step::DropCall(index) => {
            if let Some(n) = calls.drop_one(*index) {
                oracle.drop_call(n);
            }
        }
        Step::Finish { job, hold } => {
            hold.iter().for_each(|gate| world.gates.arm(*gate));
            world.protocol.finish(&world.link_of(*job).expect("a link"));
        }
        Step::FailNextOpen(job) => world
            .protocol
            .fail_next_open(&world.link_of(*job).expect("a link")),
        Step::Release => world.gates.open_all(),
        Step::Advance(by) => world.clock.advance(*by),
        Step::Crash => {
            calls.drop_all();
            world.end();
        }
        _ => {}
    }
}

/// With no process running, only a restart and the clock do anything.
async fn restart(world: &World, step: &Step) {
    match step {
        Step::Restart => {
            world.gates.open_all();
            *world.store.refusal.lock().expect("refusal") = None;
            world.start().await;
        }
        Step::Advance(by) => world.clock.advance(*by),
        Step::Finish { job, .. } => world.protocol.finish(&world.link_of(*job).expect("a link")),
        _ => {}
    }
}

/// An update to a category no one has, which never changes the job.
fn update(engine: Engine, job: JobId, is_marked: bool) -> (Kind, Work) {
    let change = bw_app::JobChange {
        category: Some(Some("no such category".to_owned())),
        ..bw_app::JobChange::default()
    };
    let work = async move { Reply::Updated(Box::new(engine.update_job(job, change).await)) };
    (Kind::Update { job, is_marked }, Box::pin(work))
}

fn clips(is_on: bool) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(if is_on { vec![world::clips()] } else { Vec::new() }),
        ..SettingsPatch::default()
    }
}

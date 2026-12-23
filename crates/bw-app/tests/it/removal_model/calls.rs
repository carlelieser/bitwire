//! The engine calls a sequence has made, each on a task of its own so a
//! later step can land while one waits at a gate.

use std::future::Future;

use bw_app::{AppError, Bulk, Data, RemovedJobs, Restored};
use bw_core::ids::{JobId, RemovalId};
use bw_core::ports::JobRecord;
use tokio::task::JoinHandle;

/// What a call asked.
#[derive(Clone, Debug)]
pub enum Kind {
    Remove {
        ids: Vec<JobId>,
        data: Data,
        into: Option<RemovalId>,
    },
    Restore {
        undo: RemovalId,
        /// What it expects, when it began alone on a removal surely open.
        expected: Option<Expected>,
    },
    Pause,
    Resume,
    /// An add of the link of a job that is gone, as the person adds the
    /// same file again.
    Add {
        link: String,
    },
    Stop,
}

/// What a restore that began alone on a removal surely open expects.
#[derive(Clone, Copy, Debug)]
pub struct Expected {
    /// What the removal held, when the model knows.
    pub held: Option<usize>,
    /// The calls begun on the removal as of this one.
    pub touched: usize,
}

/// What a call answered.
pub enum Reply {
    Removed(Box<Result<RemovedJobs, AppError>>),
    Restored(Box<Result<Restored, AppError>>),
    Paused(Result<Bulk<JobRecord>, AppError>),
    Resumed(Result<Bulk<JobRecord>, AppError>),
    Added(Box<Result<JobRecord, AppError>>),
    Stopped,
}

pub struct Call {
    pub kind: Kind,
    task: JoinHandle<Reply>,
    pub is_dropped: bool,
}

/// What became of a call that ended.
pub enum Ended {
    Answered(Kind, Reply),
    Dropped(Kind),
    Panicked(String),
}

#[derive(Default)]
pub struct Calls {
    pub live: Vec<Call>,
}

impl Calls {
    pub fn spawn(&mut self, kind: Kind, work: impl Future<Output = Reply> + Send + 'static) {
        let task = tokio::spawn(work);
        self.live.push(Call {
            kind,
            task,
            is_dropped: false,
        });
    }

    /// Drops the `index`th call still running, as a client that goes away.
    pub fn drop_one(&mut self, index: usize) {
        let running: Vec<&mut Call> = self.live.iter_mut().filter(|call| !call.is_dropped).collect();
        let count = running.len();
        if let Some(call) = running.into_iter().nth(index % count.max(1)) {
            call.task.abort();
            call.is_dropped = true;
        }
    }

    /// The calls that ended, in the order they began.
    pub async fn take_ended(&mut self) -> Vec<Ended> {
        let mut ended = Vec::new();
        let mut kept = Vec::new();
        for call in self.live.drain(..) {
            if !call.task.is_finished() {
                kept.push(call);
                continue;
            }
            ended.push(match call.task.await {
                Ok(reply) => Ended::Answered(call.kind, reply),
                Err(error) if error.is_cancelled() => Ended::Dropped(call.kind),
                Err(error) => Ended::Panicked(format!("{error:?}")),
            });
        }
        self.live = kept;
        ended
    }

    /// The removals running, dropped or not, that name `job`.
    pub fn removals_of(&self, job: JobId) -> Vec<&Kind> {
        let kinds = self.live.iter().map(|call| &call.kind);
        kinds
            .filter(|kind| matches!(kind, Kind::Remove { ids, .. } if ids.contains(&job)))
            .collect()
    }

    /// Whether a call on removal `undo` runs.
    pub fn touches(&self, undo: RemovalId) -> bool {
        self.live.iter().any(|call| match &call.kind {
            Kind::Remove { into, .. } => *into == Some(undo),
            Kind::Restore { undo: of, .. } => *of == undo,
            _ => false,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}

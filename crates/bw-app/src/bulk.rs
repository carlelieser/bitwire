//! The rule every command on jobs named by id follows (ARCHITECTURE §9.2):
//! each id is decided once, under the jobs lock, in batches of
//! `Settings::batch_size` ([`BATCH`] unless set); a job the command cannot change is skipped with its reason
//! while the others change, and nothing that changed is reported as an
//! error.

use std::future::Future;

use bw_core::ids::JobId;
use tokio::sync::broadcast;

use crate::{AppError, Engine};

/// How many ids one batch decides and stores in one transaction unless
/// `Settings::batch_size` says otherwise; the jobs lock is free for other
/// changes between batches.
pub const BATCH: usize = 1_000;

/// How a call splits its ids, and where it says that a batch failed.
#[derive(Clone, Copy)]
pub(crate) struct Batching<'a> {
    pub size: usize,
    pub warnings: &'a broadcast::Sender<String>,
}

/// Why a command left a job as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// No such job, or it was removed before its turn.
    Gone,
    /// The command does not apply to the job in its state.
    NotAllowed,
    /// The job is no longer in the state group the client confirmed.
    StateChanged,
    /// The batch that held the job failed, and the job is as it was.
    Failed(Refused),
}

impl Engine {
    /// How a call made now splits its ids.
    pub(crate) fn batching(&self) -> Batching<'_> {
        Batching {
            size: self.core.shared.settings.get().batch_size,
            warnings: &self.core.warnings,
        }
    }
}

/// What refused a failed batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The state store.
    Store,
    /// The disk.
    Disk,
    /// The engine, which is stopping, say.
    Engine,
}

impl Refused {
    fn of(error: &AppError) -> Self {
        match error {
            AppError::State(_) => Self::Store,
            AppError::Storage(_) => Self::Disk,
            _ => Self::Engine,
        }
    }

    /// As a log line names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Store => "the state store",
            Self::Disk => "the disk",
            Self::Engine => "the engine",
        }
    }
}

/// A job a command skipped, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub job: JobId,
    pub reason: Skip,
}

/// What a command on jobs named by id did: the changes, in the order of
/// the ids, and the jobs it skipped.
#[derive(Debug, PartialEq, Eq)]
pub struct Bulk<T> {
    pub done: Vec<T>,
    pub skipped: Vec<Skipped>,
}

impl<T> Default for Bulk<T> {
    fn default() -> Self {
        Self {
            done: Vec::new(),
            skipped: Vec::new(),
        }
    }
}

impl Skip {
    /// The skip `error` of one job's change is; `None` for an error that
    /// is not about the job, which fails its batch.
    pub(crate) fn of(error: &AppError) -> Option<Self> {
        match error {
            AppError::UnknownJob(_) => Some(Self::Gone),
            AppError::NotAllowed { .. } => Some(Self::NotAllowed),
            _ => None,
        }
    }
}

/// What a command's batches add up to.
pub(crate) trait Batches: Default {
    fn extend(&mut self, other: Self);
    /// Skips `ids`, which a failed batch left as they were, as `Failed`.
    fn skip_failed(&mut self, ids: &[JobId], refused: Refused);
}

impl<T> Bulk<T> {
    pub(crate) fn skip(&mut self, job: JobId, reason: Skip) {
        self.skipped.push(Skipped { job, reason });
    }

    /// Records one job's outcome; an error that is not the job's own is
    /// handed back.
    pub(crate) fn take(&mut self, job: JobId, outcome: Result<T, AppError>) -> Result<(), AppError> {
        match outcome {
            Ok(done) => self.done.push(done),
            Err(error) => self.skip(job, Skip::of(&error).ok_or(error)?),
        }
        Ok(())
    }
}

impl<T> Batches for Bulk<T> {
    fn extend(&mut self, other: Self) {
        self.done.extend(other.done);
        self.skipped.extend(other.skipped);
    }

    fn skip_failed(&mut self, ids: &[JobId], refused: Refused) {
        ids.iter().for_each(|job| self.skip(*job, Skip::Failed(refused)));
    }
}

/// Runs `batch` over `ids` a batch at a time. When a batch fails, it
/// and every later id are skipped as `Failed`, and the warnings hear it
/// once; when it is the first, nothing changed, and its error is returned.
pub(crate) async fn run<'a, A, F, Fut>(
    ids: &'a [JobId],
    batching: Batching<'_>,
    mut batch: F,
) -> Result<A, AppError>
where
    A: Batches,
    F: FnMut(&'a [JobId]) -> Fut,
    Fut: Future<Output = Result<A, AppError>>,
{
    let mut all = A::default();
    let size = batching.size.max(1);
    for (index, chunk) in ids.chunks(size).enumerate() {
        match batch(chunk).await {
            Ok(one) => all.extend(one),
            Err(error) if index == 0 => return Err(error),
            Err(error) => {
                let rest = &ids[index * size..];
                let refused = Refused::of(&error);
                // Only the kind: the message may name a file.
                let warning = format!(
                    "{} jobs skipped: their batch failed ({})",
                    rest.len(),
                    refused.name()
                );
                let _ = batching.warnings.send(warning);
                all.skip_failed(rest, refused);
                break;
            }
        }
    }
    Ok(all)
}

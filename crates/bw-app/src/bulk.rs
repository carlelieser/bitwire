//! The rule every command on jobs named by id follows (ARCHITECTURE §9.2):
//! each id is decided once, under the jobs lock, in batches of
//! [`BATCH`]; a job the command cannot change is skipped with its reason
//! while the others change, and nothing that changed is reported as an
//! error.

use std::future::Future;

use bw_core::ids::JobId;

use crate::AppError;

/// How many ids one batch decides and stores in one transaction; the jobs
/// lock is free for other changes between batches.
pub const BATCH: usize = 1_000;

/// Why a command left a job as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// No such job, or it was removed before its turn.
    Gone,
    /// The command does not apply to the job in its state.
    NotAllowed,
    /// The job is no longer in the state group the client confirmed.
    StateChanged,
    /// The store or the disk refused; the job is as it was.
    Failed,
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
    fn skip_failed(&mut self, ids: &[JobId]);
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

    fn skip_failed(&mut self, ids: &[JobId]) {
        ids.iter().for_each(|job| self.skip(*job, Skip::Failed));
    }
}

/// Runs `batch` over `ids` a batch at a time. When a batch fails, it
/// and every later id are skipped as `Failed`; when it is the first,
/// nothing changed, and its error is returned.
pub(crate) async fn run<'a, A, F, Fut>(ids: &'a [JobId], mut batch: F) -> Result<A, AppError>
where
    A: Batches,
    F: FnMut(&'a [JobId]) -> Fut,
    Fut: Future<Output = Result<A, AppError>>,
{
    let mut all = A::default();
    for (index, chunk) in ids.chunks(BATCH).enumerate() {
        match batch(chunk).await {
            Ok(one) => all.extend(one),
            Err(error) if index == 0 => return Err(error),
            Err(_) => {
                all.skip_failed(&ids[index * BATCH..]);
                break;
            }
        }
    }
    Ok(all)
}

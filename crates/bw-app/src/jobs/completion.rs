//! Where a job that completes stands in the history (FEATURES F-3.4): its
//! place in the order jobs complete in, which only moves forward, and when
//! it starts to age, by the time the engine trusts.

use bw_core::job::State;
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;

use super::{Jobs, stamp};
use crate::AppError;

impl Jobs {
    /// Notes the change on `job` by the wall clock, and returns that time.
    /// A job that has just completed takes the place after every job that
    /// completed before; the jobs lock, which the caller holds, keeps two
    /// from taking one place.
    pub(super) async fn stamp_change(
        &self,
        job: &mut JobRecord,
        previous: State,
    ) -> Result<Timestamp, AppError> {
        let at = self.clock.wall();
        stamp(job, previous, at);
        if previous != State::Complete {
            self.place_as_completed(std::slice::from_mut(job)).await?;
        }
        Ok(at)
    }

    /// Gives each `Complete` job of `jobs`, in order, the place after every
    /// job that completed before, and starts its age now, as when it has
    /// just completed. The caller holds the jobs lock.
    pub(crate) async fn place_as_completed(&self, jobs: &mut [JobRecord]) -> Result<(), AppError> {
        let mut next = self.state.last_completion().await?.map_or(1, |last| last + 1);
        let ages_from = self.ageing_start();
        for job in jobs.iter_mut().filter(|job| job.state == State::Complete) {
            job.completion = Some(next);
            job.ages_from = ages_from;
            next += 1;
        }
        Ok(())
    }

    /// When a job that completes now starts to age; `None` until the
    /// retention pass trusts a time and sets it.
    pub(crate) fn ageing_start(&self) -> Option<Timestamp> {
        let trust = self.trust.lock().expect("trust lock");
        trust.as_ref()?.ageing_start(self.reading())
    }
}

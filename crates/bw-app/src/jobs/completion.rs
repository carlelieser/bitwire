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
        if job.state == State::Complete && previous != State::Complete {
            let last = self.state.last_completion().await?;
            job.completion = Some(last.map_or(1, |last| last + 1));
            job.ages_from = self.ageing_start();
        }
        Ok(at)
    }

    /// When a job that completes now starts to age; `None` until the
    /// retention pass trusts a time and sets it.
    pub(crate) fn ageing_start(&self) -> Option<Timestamp> {
        let trust = self.trust.lock().expect("trust lock");
        trust.ageing_start(self.reading())
    }
}

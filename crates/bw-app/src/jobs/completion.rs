//! Where a job that completes stands in the history (FEATURES F-3.4): its
//! place in the order jobs complete in, which only moves forward, and when
//! it starts to age, by the time the engine trusts.

use bw_core::job::State;
use bw_core::ports::{Ageing, JobRecord, StateWrite};
use bw_core::time::Timestamp;
use bw_core::trusted_time::Reading;

use super::trust::{quoted, read_write};
use super::{Jobs, stamp};
use crate::AppError;

/// The last place handed out in the completion order. It only grows, so
/// removing the newest job never frees its place for another.
const COMPLETIONS_SETTING: &str = "history.completions";

impl Jobs {
    /// Notes the change on `job` by the wall clock, and returns that time
    /// with the writes that go with it. A job that has just completed takes
    /// the place after every job that completed before; the jobs lock,
    /// which the caller holds, keeps two from taking one place.
    pub(super) async fn stamp_change(
        &self,
        job: &mut JobRecord,
        previous: State,
    ) -> Result<(Timestamp, Vec<StateWrite>), AppError> {
        let now = self.reading();
        stamp(job, previous, now.wall);
        let placed = if previous == State::Complete {
            Vec::new()
        } else {
            self.place_completed_at(std::slice::from_mut(job), now).await?
        };
        Ok((now.wall, placed))
    }

    /// As [`Self::place_completed_at`], by the wall clock now.
    pub(crate) async fn place_as_completed(
        &self,
        jobs: &mut [JobRecord],
    ) -> Result<Vec<StateWrite>, AppError> {
        self.place_completed_at(jobs, self.reading()).await
    }

    /// Gives each `Complete` job of `jobs`, in order, the place after every
    /// job that completed before, and starts its age at `now`, as when it
    /// has just completed, never before its completion time. Returns the
    /// writes that store the order's new end and `now` as the last reading
    /// acted on, for the batch that stores the jobs. The caller holds the
    /// jobs lock.
    async fn place_completed_at(
        &self,
        jobs: &mut [JobRecord],
        now: Reading,
    ) -> Result<Vec<StateWrite>, AppError> {
        let is_complete = |job: &JobRecord| job.state == State::Complete;
        if !jobs.iter().any(is_complete) {
            return Ok(Vec::new());
        }
        let mut last = self.last_completion().await?;
        let ageing_at = self.ageing_start(now);
        for job in jobs.iter_mut().filter(|job| is_complete(job)) {
            last += 1;
            job.completion = Some(last);
            job.ages_from = ageing_at.map(|at| job.completed_at.map_or(at, |completed| at.max(completed)));
            job.ageing_at = ageing_at;
        }
        let order = StateWrite::PutSetting {
            key: COMPLETIONS_SETTING.to_owned(),
            value: last.to_string(),
        };
        Ok(vec![order, read_write(now)])
    }

    /// When a job that completes at `now` starts to age; `None` while the
    /// belief does not age it at once, and it waits for the next hold.
    fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let trust = self.belief.lock().expect("trust lock");
        trust.as_ref()?.ageing_start(now)
    }

    /// Starts at most `limit` of the complete jobs `ageing` takes ageing,
    /// in one write under the jobs lock, so a job that completes or comes
    /// back by Undo meanwhile keeps its own start; says how many.
    pub(crate) async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, AppError> {
        let _guard = self.lock.lock().await;
        Ok(self.state.start_ageing(ageing, limit).await?)
    }

    /// The last place handed out. One the store cannot read goes on from
    /// the highest place a job holds or the clock belief notes, which the
    /// engine log reports; the write that hands out the next place mends
    /// the mark.
    pub(crate) async fn last_completion(&self) -> Result<u64, AppError> {
        let Some(stored) = self.state.setting(COMPLETIONS_SETTING).await? else {
            return Ok(0);
        };
        if let Ok(last) = stored.parse() {
            return Ok(last);
        }
        let held = self.state.highest_completion().await?.unwrap_or(0);
        let highest = held.max(self.belief().await?.highest_place());
        let _ = self.warnings.send(format!(
            "{COMPLETIONS_SETTING} holds {}, which is not a count; the completion order goes on after {highest}, the highest place a job holds or the clock belief notes",
            quoted(&stored)
        ));
        Ok(highest)
    }
}

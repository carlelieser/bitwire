use bw_core::job::State;
use bw_core::ports::{Ageing, JobRecord, StateWrite};
use bw_core::time::Timestamp;
use bw_core::trusted_time::Reading;

use super::Jobs;
use super::trust::read_write;
use crate::AppError;

/// The last place handed out only grows, so removing the newest job never
/// frees its place for another.
const COMPLETIONS_SETTING: &str = "history.completions";

impl Jobs {
    pub(crate) async fn place_as_completed(
        &self,
        jobs: &mut [JobRecord],
    ) -> Result<Vec<StateWrite>, AppError> {
        self.place_completed_at(jobs, self.reading()).await
    }

    /// The caller holds the jobs lock.
    pub(super) async fn place_completed_at(
        &self,
        jobs: &mut [JobRecord],
        now: Reading,
    ) -> Result<Vec<StateWrite>, AppError> {
        let is_complete = |job: &JobRecord| job.status.state == State::Complete;
        if !jobs.iter().any(is_complete) {
            return Ok(Vec::new());
        }
        let mut last = self.last_completion().await?;
        let ageing_at = self.ageing_start(now);
        for job in jobs.iter_mut().filter(|job| is_complete(job)) {
            last += 1;
            job.retention.completion = Some(last);
            job.retention.ages_from =
                ageing_at.map(|at| job.status.completed_at.map_or(at, |completed| at.max(completed)));
            job.retention.ageing_at = ageing_at;
        }
        let order = StateWrite::PutSetting {
            key: COMPLETIONS_SETTING.to_owned(),
            value: last.to_string(),
        };
        Ok(vec![order, read_write(now)])
    }

    fn ageing_start(&self, now: Reading) -> Option<Timestamp> {
        let trust = self.belief.lock().expect("trust lock");
        trust.as_ref()?.ageing_start(now)
    }

    /// One write under the jobs lock, so a job that completes or comes back
    /// by Undo meanwhile keeps its own start.
    pub(crate) async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, AppError> {
        let _guard = self.lock.lock().await;
        Ok(self.state.start_ageing(ageing, limit).await?)
    }

    /// One the store cannot read goes on from the highest place a job holds
    /// or the clock belief notes; the write that hands out the next place
    /// mends the mark.
    pub(crate) async fn last_completion(&self) -> Result<u64, AppError> {
        let Some(stored) = self.state.setting(COMPLETIONS_SETTING).await? else {
            return Ok(0);
        };
        if let Ok(last) = stored.parse() {
            return Ok(last);
        }
        let held = self.state.highest_completion().await?.unwrap_or(0);
        let highest = held.max(self.belief().await?.highest_place());
        self.warnings.send(format!(
            "{COMPLETIONS_SETTING} does not hold a count; the completion order goes on after the highest place a job holds or the clock belief notes"
        ));
        Ok(highest)
    }
}

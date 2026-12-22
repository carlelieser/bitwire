//! The jobs of a [`History`]: seeded as stored before, or downloaded now.

use std::sync::atomic::Ordering;

use bw_app::AddJob;
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::super::{URL, active_job};
use super::{DAY, History, START};

impl History {
    /// A job stored as one that completed before the completion order was
    /// kept: placed and aged by its completion time.
    pub async fn seed(&self, state: State, completed: Option<i64>) -> JobId {
        let mut job = active_job(self.fixture.engine.default_queue());
        let id = JobId::from_parts(0, u128::from(self.next.fetch_add(1, Ordering::SeqCst)));
        job.id = id;
        job.state = state;
        job.completed_at = completed.map(Timestamp);
        job.completion = completed.map(|at| u64::try_from(at).expect("after 1970"));
        job.ages_from = job.completed_at;
        let write = StateWrite::put_job(job);
        self.fixture.state.commit(vec![write]).await.expect("seed");
        id
    }

    /// A complete job stored before its ageing start was kept, as an
    /// upgrade finds it: placed in the order, not yet ageing.
    pub async fn seed_unaged(&self, completed: i64) -> JobId {
        self.seed_unaged_many(1, completed).await[0]
    }

    /// `count` such jobs, stored in one write, placed in the order of
    /// their ids.
    pub async fn seed_unaged_many(&self, count: usize, completed: i64) -> Vec<JobId> {
        let jobs: Vec<JobRecord> = (0..count)
            .map(|_| {
                let mut job = active_job(self.fixture.engine.default_queue());
                let n = self.next.fetch_add(1, Ordering::SeqCst);
                job.id = JobId::from_parts(0, u128::from(n));
                job.state = State::Complete;
                job.completed_at = Some(Timestamp(completed));
                job.completion = Some(n);
                job
            })
            .collect();
        let ids = jobs.iter().map(|job| job.id).collect();
        let writes = jobs.into_iter().map(StateWrite::put_job).collect();
        self.fixture.state.commit(writes).await.expect("unaged");
        ids
    }

    /// A complete job that finished `days` days before the clock started.
    pub async fn complete(&self, days: i64) -> JobId {
        self.seed(State::Complete, Some(START - days * DAY)).await
    }

    /// A job the engine downloads to the end now, by the wall clock it reads.
    pub async fn download(&self) -> JobRecord {
        let add = AddJob {
            input: Locator::parse(URL).expect("URL"),
            directory: None,
            queue: None,
        };
        let id = self.fixture.engine.add(add).await.expect("add").id;
        self.fixture.wait_for_state(id, State::Complete).await
    }

    pub async fn is_listed(&self, id: JobId) -> bool {
        self.fixture.state.job(id).await.expect("read").is_some()
    }

    pub async fn listed(&self) -> usize {
        self.fixture.state.jobs(None).await.expect("jobs").len()
    }

    pub async fn patch(&self, text: &str) {
        let patch = SettingsPatch {
            history_retention: Some(text.to_owned()),
            ..SettingsPatch::default()
        };
        self.fixture.engine.patch_settings(&patch).await.expect("patch");
    }
}

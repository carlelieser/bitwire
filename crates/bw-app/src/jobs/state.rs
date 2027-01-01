use std::ops::Deref;
use std::sync::Arc;

use async_trait::async_trait;
use bw_core::add_key::AddKey;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::locator::Locator;
use bw_core::log::JobLog;
use bw_core::ports::{
    Ageing, Committed, DomainEvent, EventSink, FoundJobs, HistoryCut, HistoryEntry, HostProfile,
    JobBelongings, JobCursor, JobMatch, JobPage, JobQuery, JobRecord, QueueRecord, RemovalWork,
    ResourceRecord, SealedContext, StateError, StatePort, StateWrite,
};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{InfoHashes, TorrentProgress, TorrentRecord};

/// Wraps a `StatePort` and publishes a job's `JobAdded` or `JobRemoved`
/// event after a commit that creates or deletes it, returning what it
/// published. Other writes are forwarded without an event here; the
/// caller publishes their own event after the commit.
pub struct PublishingState {
    inner: Arc<dyn StatePort>,
    events: Arc<dyn EventSink>,
}

impl PublishingState {
    pub fn new(inner: Arc<dyn StatePort>, events: Arc<dyn EventSink>) -> Self {
        Self { inner, events }
    }

    /// Commits `writes`, then publishes the job events they imply and
    /// returns them. The commit goes through the wrapped port, so a
    /// failed commit publishes nothing.
    pub async fn commit_with_events(
        &self,
        writes: Vec<StateWrite>,
    ) -> Result<(Committed, Vec<DomainEvent>), StateError> {
        let mut new_jobs = Vec::new();
        let mut deleted = Vec::new();
        for write in &writes {
            match write {
                StateWrite::PutJob(job) => {
                    if self.inner.job(job.id).await?.is_none() {
                        new_jobs.push((job.id, job.queue));
                    }
                }
                StateWrite::DeleteJob(id) => deleted.push(*id),
                _ => {}
            }
        }
        let committed = self.inner.commit(writes).await?;
        let mut published = Vec::new();
        for (job, queue) in new_jobs {
            let event = DomainEvent::JobAdded { job, queue };
            self.events.publish(event.clone());
            published.push(event);
        }
        for job in deleted {
            let event = DomainEvent::JobRemoved { job };
            self.events.publish(event.clone());
            published.push(event);
        }
        Ok((committed, published))
    }
}

impl Deref for PublishingState {
    type Target = dyn StatePort;

    fn deref(&self) -> &Self::Target {
        &*self.inner
    }
}

#[async_trait]
impl StatePort for PublishingState {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<Committed, StateError> {
        self.commit_with_events(writes)
            .await
            .map(|(committed, _)| committed)
    }

    fn folder(&self) -> Option<std::path::PathBuf> {
        self.inner.folder()
    }

    async fn queues(&self) -> Result<Vec<QueueRecord>, StateError> {
        self.inner.queues().await
    }

    async fn job(&self, id: JobId) -> Result<Option<JobRecord>, StateError> {
        self.inner.job(id).await
    }

    async fn jobs(&self, queue: Option<QueueId>) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs(queue).await
    }

    async fn jobs_by_ids(&self, ids: &[JobId]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_by_ids(ids).await
    }

    async fn belongings(&self, ids: &[JobId]) -> Result<Vec<JobBelongings>, StateError> {
        self.inner.belongings(ids).await
    }

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.inner.resources(job).await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.inner.segment_map(resource).await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        self.inner.setting(key).await
    }

    async fn history(&self, cut: HistoryCut) -> Result<Vec<HistoryEntry>, StateError> {
        self.inner.history(cut).await
    }

    async fn count_history(&self, cut: HistoryCut) -> Result<u64, StateError> {
        self.inner.count_history(cut).await
    }

    async fn highest_completion(&self) -> Result<Option<u64>, StateError> {
        self.inner.highest_completion().await
    }

    async fn latest_ageing_start(&self) -> Result<Option<Timestamp>, StateError> {
        self.inner.latest_ageing_start().await
    }

    async fn start_ageing(&self, ageing: Ageing, limit: u32) -> Result<u64, StateError> {
        self.inner.start_ageing(ageing, limit).await
    }

    async fn request_context(&self, job: JobId) -> Result<Option<SealedContext>, StateError> {
        self.inner.request_context(job).await
    }

    async fn last_response(&self, job: JobId) -> Result<Option<ProbeResponse>, StateError> {
        self.inner.last_response(job).await
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.inner.host_profile(host).await
    }

    async fn find_jobs(&self, query: &JobQuery) -> Result<FoundJobs, StateError> {
        self.inner.find_jobs(query).await
    }

    async fn list_jobs(&self, query: &JobQuery) -> Result<JobPage<JobRecord>, StateError> {
        self.inner.list_jobs(query).await
    }

    async fn list_job_ids(&self, query: &JobQuery) -> Result<JobPage<JobCursor>, StateError> {
        self.inner.list_job_ids(query).await
    }

    async fn id_prefix_lengths(&self, ids: &[JobId]) -> Result<Vec<usize>, StateError> {
        self.inner.id_prefix_lengths(ids).await
    }

    async fn count_jobs(&self, filter: &JobMatch) -> Result<u64, StateError> {
        self.inner.count_jobs(filter).await
    }

    async fn job_counts(&self) -> Result<bw_core::ports::JobCounts, StateError> {
        self.inner.job_counts().await
    }

    async fn jobs_with_inputs(&self, inputs: &[Locator]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_with_inputs(inputs).await
    }

    async fn jobs_sharing_hashes(&self, hashes: &[InfoHashes]) -> Result<Vec<JobRecord>, StateError> {
        self.inner.jobs_sharing_hashes(hashes).await
    }

    async fn held_keys(&self, keys: &[AddKey]) -> Result<Vec<bw_core::add_key::HeldKey>, StateError> {
        self.inner.held_keys(keys).await
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.inner.job_log(job, after).await
    }

    async fn job_with_log(
        &self,
        job: JobId,
        after: Option<u64>,
    ) -> Result<Option<(JobRecord, JobLog)>, StateError> {
        self.inner.job_with_log(job, after).await
    }

    async fn torrent(&self, job: JobId) -> Result<Option<TorrentRecord>, StateError> {
        self.inner.torrent(job).await
    }

    async fn torrent_progress(&self, job: JobId) -> Result<Option<TorrentProgress>, StateError> {
        self.inner.torrent_progress(job).await
    }

    async fn removal_work(&self, limit: usize) -> Result<Vec<RemovalWork>, StateError> {
        self.inner.removal_work(limit).await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.inner.purge().await
    }

    async fn checkpoint(&self) -> Result<(), StateError> {
        self.inner.checkpoint().await
    }

    async fn scrub_backups(&self) -> Result<(), StateError> {
        self.inner.scrub_backups().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw_testkit::fakes::MemoryState;

    struct CollectingSink {
        events: std::sync::Mutex<Vec<DomainEvent>>,
    }

    impl EventSink for CollectingSink {
        fn publish(&self, event: DomainEvent) {
            self.events.lock().expect("events lock").push(event);
        }
    }

    fn make_job(id: JobId) -> JobRecord {
        JobRecord::queued(
            id,
            QueueId::from_parts(1, 0),
            Locator::parse("https://example.invalid/file").expect("fixture URL"),
        )
    }

    #[tokio::test]
    async fn commit_publishes_added_and_removed_after_commit() {
        let inner = Arc::new(MemoryState::default());
        let sink = Arc::new(CollectingSink {
            events: std::sync::Mutex::new(Vec::new()),
        });
        inner
            .commit(vec![StateWrite::PutQueue(bw_core::ports::QueueRecord {
                id: QueueId::from_parts(1, 0),
                name: "test".to_owned(),
                max_active: 1,
                directory: None,
                is_paused: false,
                position: 0,
                download_limit: None,
            })])
            .await
            .expect("queue seeded");
        let state = PublishingState::new(inner.clone(), sink.clone() as Arc<dyn EventSink>);

        let job_id = JobId::from_parts(7, 0);
        let (_, published) = state
            .commit_with_events(vec![StateWrite::put_job(make_job(job_id))])
            .await
            .expect("commit succeeds");
        assert_eq!(published.len(), 1);
        assert!(matches!(published[0], DomainEvent::JobAdded { job, .. } if job == job_id));

        // A second put of the same job is not a new job.
        let (_, published) = state
            .commit_with_events(vec![StateWrite::put_job(make_job(job_id))])
            .await
            .expect("commit succeeds");
        assert!(published.is_empty());

        // A delete publishes JobRemoved.
        let (_, published) = state
            .commit_with_events(vec![StateWrite::DeleteJob(job_id)])
            .await
            .expect("commit succeeds");
        assert_eq!(published, vec![DomainEvent::JobRemoved { job: job_id }]);

        // Non-job writes publish nothing.
        let (_, published) = state
            .commit_with_events(vec![StateWrite::PutSetting {
                key: "test".to_owned(),
                value: "1".to_owned(),
            }])
            .await
            .expect("commit succeeds");
        assert!(published.is_empty());
    }
}

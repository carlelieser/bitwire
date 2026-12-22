//! A state store that refuses the first batch storing a connection's
//! failure, as a checkpoint whose commit fails once.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::log::{JobLog, LogEvent};
use bw_core::ports::{
    HostProfile, JobRecord, QueueRecord, ResourceRecord, StateError, StateErrorKind, StatePort, StateWrite,
};
use bw_testkit::fakes::MemoryState;

pub struct FailingLog {
    pub inner: Arc<MemoryState>,
    has_failed: AtomicBool,
}

impl FailingLog {
    pub fn new(inner: Arc<MemoryState>) -> Self {
        Self {
            inner,
            has_failed: AtomicBool::new(false),
        }
    }

    pub fn has_failed(&self) -> bool {
        self.has_failed.load(Ordering::SeqCst)
    }
}

fn logs_a_connection_failure(write: &StateWrite) -> bool {
    matches!(
        write,
        StateWrite::AppendLog { entry, .. } if matches!(entry.event, LogEvent::ConnectionFailed { .. })
    )
}

#[async_trait]
impl StatePort for FailingLog {
    async fn commit(&self, writes: Vec<StateWrite>) -> Result<(), StateError> {
        let is_refused = writes.iter().any(logs_a_connection_failure) && !self.has_failed();
        if is_refused {
            self.has_failed.store(true, Ordering::SeqCst);
            return Err(StateError::new(StateErrorKind::Io, "disk I/O error"));
        }
        self.inner.commit(writes).await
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

    async fn resources(&self, job: JobId) -> Result<Vec<ResourceRecord>, StateError> {
        self.inner.resources(job).await
    }

    async fn segment_map(&self, resource: ResourceId) -> Result<Option<Vec<u8>>, StateError> {
        self.inner.segment_map(resource).await
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StateError> {
        self.inner.setting(key).await
    }

    async fn host_profile(&self, host: &str) -> Result<Option<HostProfile>, StateError> {
        self.inner.host_profile(host).await
    }

    async fn search(&self, query: &str) -> Result<Vec<JobId>, StateError> {
        self.inner.search(query).await
    }

    async fn job_log(&self, job: JobId, after: Option<u64>) -> Result<JobLog, StateError> {
        self.inner.job_log(job, after).await
    }

    async fn purge(&self) -> Result<(), StateError> {
        self.inner.purge().await
    }
}

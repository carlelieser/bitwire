use bw_core::ids::QueueId;
use bw_core::job::State;
use bw_core::log::LogEvent;
use bw_core::ports::{JobRecord, JobScheduling, JobStatus, QueueRecord, StateWrite};
use bw_core::scheduler::holds_slot;

use crate::jobs::Jobs;
use crate::{AppError, Settings, category, fresh, log};

const DEFAULT_QUEUE_SETTING: &str = "queues.default";
const DEFAULT_QUEUE_SLOTS: u16 = 3;

pub(crate) async fn default_queue(jobs: &Jobs) -> Result<QueueId, AppError> {
    let stored = jobs.state.setting(DEFAULT_QUEUE_SETTING).await?;
    if let Some(id) = stored.and_then(|text| text.parse().ok()) {
        return Ok(id);
    }
    let queue = QueueRecord {
        id: fresh::id(&*jobs.clock, QueueId::from_parts),
        name: "Default".to_owned(),
        max_active: DEFAULT_QUEUE_SLOTS,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let setting = StateWrite::PutSetting {
        key: DEFAULT_QUEUE_SETTING.to_owned(),
        value: queue.id.to_string(),
    };
    let id = queue.id;
    jobs.commit(vec![StateWrite::PutQueue(queue), setting]).await?;
    Ok(id)
}

pub(crate) async fn sweep_finished_private(jobs: &Jobs) -> Result<(), AppError> {
    let stored = jobs.state.jobs(None).await?.into_iter();
    let finished =
        stored.filter(|job| job.placement.is_private_download && job.status.state == State::Complete);
    let writes: Vec<StateWrite> = finished.map(|job| StateWrite::DeleteJob(job.id)).collect();
    if writes.is_empty() {
        return Ok(());
    }
    jobs.commit(writes).await
}

/// Recovery, not a transition: work in flight ended with the previous
/// process.
pub(crate) async fn requeue_interrupted(jobs: &Jobs) -> Result<(), AppError> {
    let interrupted = jobs
        .state
        .jobs(None)
        .await?
        .into_iter()
        .filter(|job| holds_slot(job.status.state));
    let at = jobs.clock.wall();
    let mut writes = Vec::new();
    for job in interrupted {
        if !was_stopped(jobs, &job).await? {
            writes.push(log::note(job.id, at, LogEvent::Interrupted));
        }
        // When the run ended is unknown, so it adds no time.
        writes.push(StateWrite::put_job(JobRecord {
            status: JobStatus {
                state: State::Queued,
                ..job.clone().status
            },
            scheduling: JobScheduling {
                retry_at: None,
                ..job.clone().scheduling
            },
            ..job
        }));
    }
    jobs.commit(writes).await
}

async fn was_stopped(jobs: &Jobs, job: &JobRecord) -> Result<bool, AppError> {
    let log = jobs.state.job_log(job.id, None).await?;
    let newest = log.entries.last().map(|logged| &logged.entry.event);
    Ok(newest == Some(&LogEvent::Stopped))
}

pub(crate) async fn regain_unknown(jobs: &Jobs, settings: &Settings) -> Result<(), AppError> {
    let held = jobs.hold().await;
    let mut writes = Vec::new();
    for mut job in jobs.state.jobs(None).await? {
        if category::keep_known(&mut job, settings) {
            writes.push(StateWrite::put_job(job));
        }
    }
    if writes.is_empty() {
        return Ok(());
    }
    held.commit(writes).await.map(|_| ())
}

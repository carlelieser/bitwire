//! What the engine does once as it starts: find or create the default queue,
//! and queue again the jobs a previous run left mid-transfer.

use bw_core::ids::QueueId;
use bw_core::job::State;
use bw_core::log::LogEvent;
use bw_core::ports::{JobRecord, QueueRecord, StateWrite};
use bw_core::scheduler::holds_slot;

use crate::jobs::Jobs;
use crate::{AppError, fresh, log};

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
    };
    let setting = StateWrite::PutSetting {
        key: DEFAULT_QUEUE_SETTING.to_owned(),
        value: queue.id.to_string(),
    };
    let id = queue.id;
    jobs.commit(vec![StateWrite::PutQueue(queue), setting]).await?;
    Ok(id)
}

/// Work in flight died with the previous process; such jobs queue again and
/// resume from their last checkpoint. This is recovery, not a transition.
pub(crate) async fn requeue_interrupted(jobs: &Jobs) -> Result<(), AppError> {
    let interrupted = jobs
        .state
        .jobs(None)
        .await?
        .into_iter()
        .filter(|job| holds_slot(job.state));
    let at = jobs.clock.wall();
    let writes: Vec<StateWrite> = interrupted
        .flat_map(|job| {
            let logged = log::note(job.id, at, LogEvent::Interrupted);
            let requeued = StateWrite::put_job(JobRecord {
                state: State::Queued,
                // When the crash ended the run is unknown, so it adds no time.
                started_at: None,
                retry_at: None,
                ..job
            });
            [requeued, logged]
        })
        .collect();
    jobs.commit(writes).await
}

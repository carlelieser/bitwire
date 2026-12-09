//! The engine's use cases (`job.add`, `job.pause`, ...) and the scheduler
//! task that starts queued jobs as slots free up.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::locator::{Handles, Locator};
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, ProtocolPort, QueueRecord, StateWrite, StoragePort};
use bw_core::scheduler::{admit, holds_slot};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::actor::{self, Stop};
use crate::checkpoint::{self, Checkpointer};
use crate::jobs::Jobs;
use crate::{AppError, Ports, Settings, fresh, name};

const DEFAULT_QUEUE_SETTING: &str = "queues.default";
const DEFAULT_QUEUE_SLOTS: u16 = 3;

/// What the job actors share.
pub(crate) struct Shared {
    pub jobs: Jobs,
    pub storage: Arc<dyn StoragePort>,
    pub protocols: Vec<Arc<dyn ProtocolPort>>,
    pub settings: Settings,
    pub checkpointer: Checkpointer,
}

impl Shared {
    /// The adapter with the strongest claim on the job's input.
    pub fn protocol_for(&self, job: &JobRecord) -> Option<Arc<dyn ProtocolPort>> {
        self.protocol_for_input(&job.input)
    }

    pub fn protocol_for_input(&self, input: &Locator) -> Option<Arc<dyn ProtocolPort>> {
        let claims = self
            .protocols
            .iter()
            .map(|protocol| (protocol.handles(input), protocol));
        let (claim, protocol) = claims.max_by_key(|(claim, _)| *claim)?;
        (claim != Handles::No).then(|| Arc::clone(protocol))
    }

    pub fn target(&self, job: &JobRecord, file_name: &str) -> Result<TargetPath, AppError> {
        let folder = job.directory.as_ref().unwrap_or(&self.settings.default_dir);
        TargetPath::new(folder.join(file_name)).map_err(|error| AppError::InvalidInput(error.to_string()))
    }
}

struct Running {
    stop: watch::Sender<Option<Stop>>,
    task: JoinHandle<()>,
}

pub(crate) struct Core {
    pub(crate) shared: Shared,
    running: Mutex<HashMap<JobId, Running>>,
    kick: mpsc::UnboundedSender<()>,
}

/// A new download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddJob {
    pub input: Locator,
    /// Absolute folder; `None` uses `storage.default_dir`.
    pub directory: Option<PathBuf>,
}

/// The running engine. Cloning shares it.
#[derive(Clone)]
pub struct Engine {
    pub(crate) core: Arc<Core>,
    default_queue: QueueId,
}

impl Engine {
    /// Recovers jobs a previous run left mid-transfer and starts scheduling.
    pub async fn start(ports: Ports, settings: Settings) -> Result<Self, AppError> {
        absolute(&settings.default_dir)?;
        let jobs = Jobs::new(ports.state, ports.events, ports.clock);
        let default_queue = default_queue(&jobs).await?;
        requeue_interrupted(&jobs).await?;
        let (kick, kicks) = mpsc::unbounded_channel();
        let shared = Shared {
            jobs,
            storage: ports.storage,
            protocols: ports.protocols,
            settings,
            checkpointer: Checkpointer::default(),
        };
        let core = Arc::new(Core {
            shared,
            running: Mutex::new(HashMap::new()),
            kick,
        });
        tokio::spawn(schedule_on_kick(Arc::downgrade(&core), kicks));
        let interval = core.shared.settings.checkpoint_interval;
        tokio::spawn(checkpoint::run(Arc::downgrade(&core), interval));
        core.kick();
        Ok(Self { core, default_queue })
    }

    pub async fn add(&self, add: AddJob) -> Result<JobRecord, AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        let jobs = &self.core.shared.jobs;
        let job = JobRecord {
            id: fresh::id(&*jobs.clock, JobId::from_parts),
            queue: self.default_queue,
            name: name::from_locator(&add.input),
            input: add.input,
            state: State::Queued,
            directory: add.directory,
            total_bytes: None,
            completed_bytes: 0,
            created_at: jobs.clock.wall(),
            completed_at: None,
        };
        if self.core.shared.protocol_for(&job).is_none() {
            return Err(AppError::Unsupported(job.input.to_string()));
        }
        jobs.commit(vec![StateWrite::PutJob(job.clone())]).await?;
        jobs.events.publish(DomainEvent::JobAdded {
            job: job.id,
            queue: job.queue,
        });
        self.core.kick();
        Ok(job)
    }

    pub async fn pause(&self, id: JobId) -> Result<JobRecord, AppError> {
        let job = self
            .core
            .shared
            .jobs
            .apply(id, Event::Pause(PauseReason::User), "job.pause")
            .await?;
        self.core.stop(id, Stop::Pause);
        self.core.kick();
        Ok(job)
    }

    pub async fn resume(&self, id: JobId) -> Result<JobRecord, AppError> {
        let job = self
            .core
            .shared
            .jobs
            .apply(id, Event::Resume(ResumeScope::Job), "job.resume")
            .await?;
        self.core.kick();
        Ok(job)
    }

    /// Deletes the job and its unfinished part file; a finished file stays.
    pub async fn remove(&self, id: JobId) -> Result<(), AppError> {
        let job = self.core.shared.jobs.get(id).await?;
        let running = self.core.take_running(id);
        if let Some(running) = running {
            running.stop.send_replace(Some(Stop::Remove));
            // The actor deletes its part; its outcome matters no more than the job's.
            drop(running.task.await);
        } else if job.state != State::Complete {
            self.discard_part(&job).await?;
        }
        let jobs = &self.core.shared.jobs;
        jobs.commit(vec![StateWrite::DeleteJob(id)]).await?;
        jobs.events.publish(DomainEvent::JobRemoved { job: id });
        self.core.kick();
        Ok(())
    }

    async fn discard_part(&self, job: &JobRecord) -> Result<(), AppError> {
        let shared = &self.core.shared;
        let Some(resource) = shared.jobs.state.resources(job.id).await?.into_iter().next() else {
            return Ok(());
        };
        let target = shared.target(job, &resource.name)?;
        let failed = AppError::Storage;
        let part = shared.storage.prepare(&target, None).await.map_err(failed)?;
        shared.storage.discard(part).await.map_err(failed)
    }
}

impl Core {
    fn kick(&self) {
        // Fails only once the scheduler task has ended with the engine.
        self.kick.send(()).ok();
    }

    fn stop(&self, id: JobId, stop: Stop) {
        if let Some(running) = self.lock_running().get(&id) {
            running.stop.send_replace(Some(stop));
        }
    }

    fn take_running(&self, id: JobId) -> Option<Running> {
        self.lock_running().remove(&id)
    }

    fn lock_running(&self) -> std::sync::MutexGuard<'_, HashMap<JobId, Running>> {
        self.running.lock().expect("running jobs lock")
    }
}

/// Starts admitted jobs whenever something may have freed or filled a slot.
async fn schedule_on_kick(core: Weak<Core>, mut kicks: mpsc::UnboundedReceiver<()>) {
    while kicks.recv().await.is_some() {
        while kicks.try_recv().is_ok() {}
        let Some(core) = core.upgrade() else {
            return;
        };
        // A failed read leaves jobs queued; the next kick tries again.
        drop(schedule(&core).await);
    }
}

async fn schedule(core: &Arc<Core>) -> Result<(), AppError> {
    let state = &core.shared.jobs.state;
    let (queues, jobs) = (state.queues().await?, state.jobs(None).await?);
    for id in admit(&queues, &jobs) {
        if core
            .shared
            .jobs
            .apply(id, Event::SlotGranted, "schedule")
            .await
            .is_ok()
        {
            spawn(core, id);
        }
    }
    Ok(())
}

fn spawn(core: &Arc<Core>, id: JobId) {
    let (stop, stops) = watch::channel(None);
    let task_core = Arc::clone(core);
    let mut running = core.lock_running();
    let task = tokio::spawn(async move {
        actor::run(&task_core.shared, id, stops).await;
        task_core.take_running(id);
        task_core.kick();
    });
    running.insert(id, Running { stop, task });
}

fn absolute(folder: &std::path::Path) -> Result<(), AppError> {
    if folder.is_absolute() {
        return Ok(());
    }
    Err(AppError::InvalidInput(format!(
        "folder {} is not absolute",
        folder.display()
    )))
}

async fn default_queue(jobs: &Jobs) -> Result<QueueId, AppError> {
    let stored = jobs.state.setting(DEFAULT_QUEUE_SETTING).await?;
    if let Some(id) = stored.and_then(|text| text.parse().ok()) {
        return Ok(id);
    }
    let queue = QueueRecord {
        id: fresh::id(&*jobs.clock, QueueId::from_parts),
        name: "Default".to_owned(),
        max_active: DEFAULT_QUEUE_SLOTS,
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
async fn requeue_interrupted(jobs: &Jobs) -> Result<(), AppError> {
    let interrupted = jobs
        .state
        .jobs(None)
        .await?
        .into_iter()
        .filter(|job| holds_slot(job.state));
    let writes: Vec<StateWrite> = interrupted
        .map(|job| {
            StateWrite::PutJob(JobRecord {
                state: State::Queued,
                ..job
            })
        })
        .collect();
    jobs.commit(writes).await
}

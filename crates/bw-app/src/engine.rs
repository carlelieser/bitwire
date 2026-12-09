//! The engine's use cases (`job.add`, `job.pause`, ...) and the scheduler
//! task that starts queued jobs as slots free up.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, PauseReason, ResumeScope, State};
use bw_core::locator::{Handles, Locator};
use bw_core::path::TargetPath;
use bw_core::ports::{DomainEvent, JobRecord, Preallocate, ProtocolPort, StateWrite, StoragePort};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::actor::Stop;
use crate::checkpoint::{self, Checkpointer};
use crate::jobs::Jobs;
use crate::schedule;
use crate::settings::{self, LiveSettings};
use crate::startup::{default_queue, requeue_interrupted};
use crate::{AppError, Ports, Settings, fresh, name};

/// What the job actors share.
pub(crate) struct Shared {
    pub jobs: Jobs,
    pub storage: Arc<dyn StoragePort>,
    pub protocols: Vec<Arc<dyn ProtocolPort>>,
    pub settings: LiveSettings,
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
        let settings = self.settings.get();
        let folder = job.directory.as_ref().unwrap_or(&settings.default_dir);
        TargetPath::new(folder.join(file_name)).map_err(|error| AppError::InvalidInput(error.to_string()))
    }
}

pub(crate) struct Running {
    pub stop: watch::Sender<Option<Stop>>,
    pub task: JoinHandle<()>,
}

pub(crate) struct Core {
    pub(crate) shared: Shared,
    running: Mutex<HashMap<JobId, Running>>,
    kick: mpsc::UnboundedSender<()>,
    /// Set by `Engine::stop`; no job starts after it.
    pub(crate) is_stopping: AtomicBool,
}

/// A new download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddJob {
    pub input: Locator,
    /// Absolute folder; `None` uses the queue's, else `storage.default_dir`.
    pub directory: Option<PathBuf>,
    /// `None` adds to the default queue.
    pub queue: Option<QueueId>,
}

/// The running engine. Cloning shares it.
#[derive(Clone)]
pub struct Engine {
    pub(crate) core: Arc<Core>,
    pub(crate) default_queue: QueueId,
}

impl Engine {
    /// Recovers jobs a previous run left mid-transfer and starts scheduling.
    pub async fn start(ports: Ports, settings: Settings) -> Result<Self, AppError> {
        absolute(&settings.default_dir)?;
        let jobs = Jobs::new(ports.state, ports.events, ports.clock);
        let settings = LiveSettings::load(&jobs, settings).await?;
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
            is_stopping: AtomicBool::new(false),
        });
        tokio::spawn(schedule::on_kick(Arc::downgrade(&core), kicks));
        let interval = core.shared.settings.get().checkpoint_interval;
        tokio::spawn(checkpoint::run(Arc::downgrade(&core), interval));
        core.kick();
        Ok(Self { core, default_queue })
    }

    /// Adds a job; its folder is fixed now, so a later change to
    /// `storage.default_dir` leaves its part file where it is.
    pub async fn add(&self, add: AddJob) -> Result<JobRecord, AppError> {
        if let Some(directory) = &add.directory {
            absolute(directory)?;
        }
        let queue = self.queue(add.queue.unwrap_or(self.default_queue)).await?;
        let directory = add
            .directory
            .or(queue.directory)
            .unwrap_or_else(|| self.core.shared.settings.get().default_dir.clone());
        let jobs = &self.core.shared.jobs;
        let position = jobs.next_position().await?;
        let job = JobRecord {
            id: fresh::id(&*jobs.clock, JobId::from_parts),
            queue: queue.id,
            name: name::from_locator(&add.input),
            input: add.input,
            state: State::Queued,
            directory: Some(directory),
            total_bytes: None,
            completed_bytes: 0,
            created_at: jobs.clock.wall(),
            completed_at: None,
            position,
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

    pub fn settings(&self) -> SettingsView {
        settings::view(&self.core.shared.settings.get())
    }

    /// Applies `patch` to the settings, or changes nothing if any value is invalid.
    pub async fn patch_settings(&self, patch: &SettingsPatch) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let next = shared.settings.patch(&shared.jobs, patch).await?;
        Ok(settings::view(&next))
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
        let part = shared
            .storage
            .prepare(&target, None, Preallocate::Auto)
            .await
            .map_err(failed)?;
        shared.storage.discard(part).await.map_err(failed)
    }
}

impl Core {
    pub(crate) fn kick(&self) {
        // Fails only once the scheduler task has ended with the engine.
        self.kick.send(()).ok();
    }

    pub(crate) fn stop(&self, id: JobId, stop: Stop) {
        if let Some(running) = self.lock_running().get(&id) {
            running.stop.send_replace(Some(stop));
        }
    }

    /// Stops the job's transfer, if one runs, and waits until it has let go
    /// of its part.
    pub(crate) async fn halt(&self, id: JobId, stop: Stop) {
        if let Some(running) = self.take_running(id) {
            running.stop.send_replace(Some(stop));
            // The transfer's own outcome is moot once it is told to stop.
            drop(running.task.await);
        }
    }

    pub(crate) fn take_running(&self, id: JobId) -> Option<Running> {
        self.lock_running().remove(&id)
    }

    pub(crate) fn lock_running(&self) -> std::sync::MutexGuard<'_, HashMap<JobId, Running>> {
        self.running.lock().expect("running jobs lock")
    }
}

pub(crate) fn absolute(folder: &std::path::Path) -> Result<(), AppError> {
    if folder.is_absolute() {
        return Ok(());
    }
    Err(AppError::InvalidInput(format!(
        "folder {} is not absolute",
        folder.display()
    )))
}

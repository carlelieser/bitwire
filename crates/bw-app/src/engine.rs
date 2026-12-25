//! The engine's use cases (`job.add`, `job.pause`, ...) and the scheduler
//! task that starts queued jobs as slots free up.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use bw_core::api::settings::{SettingsPatch, SettingsView};
use bw_core::checksum::Algorithm;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Event, PauseReason, ResumeScope};
use bw_core::ports::JobRecord;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use crate::actor::Stop;
use crate::caps::ConnectionCaps;
use crate::checkpoint::{self, Checkpointer};
use crate::contexts::Contexts;
use crate::gateway::Gateway;
use crate::jobs::Jobs;
use crate::link_logins::Logins;
use crate::owed_work::finish_owed_work;
use crate::removals::Removals;
use crate::settings::{Layers, LiveSettings};
use crate::startup::{default_queue, regain_unknown, requeue_interrupted};
use crate::torrent::Announcing;
use crate::{AppError, Ports, Settings};
use crate::{limits, link_logins, network_input, retention, schedule};

use self::defaults::check_defaults;
pub(crate) use self::defaults::{absolute, unicode};
pub(crate) use self::shared::Shared;

mod defaults;
mod shared;

pub(crate) struct Running {
    pub stop: watch::Sender<Option<Stop>>,
    pub task: JoinHandle<()>,
}

pub(crate) struct Core {
    pub(crate) shared: Shared,
    running: Mutex<BTreeMap<JobId, Running>>,
    kick: mpsc::UnboundedSender<()>,
    /// Set by `Engine::stop`; no job starts after it.
    pub(crate) is_stopping: AtomicBool,
    /// Read by each batch `Engine::whole` runs; `Engine::stop` takes it
    /// to wait for them.
    pub(crate) batches: tokio::sync::RwLock<()>,
    /// When `Engine::stop` was first asked, on the engine's clock.
    pub(crate) stop_asked: watch::Sender<Option<std::time::Instant>>,
    /// Held by `Engine::stop` to its end, so a second stop returns only
    /// once the first has stopped every transfer.
    pub(crate) stopping: tokio::sync::Mutex<()>,
    /// One add at a time, so two cannot both miss the other's duplicate.
    pub(crate) adding: tokio::sync::Mutex<()>,
    /// One restore batch at a time, so two cannot bring the same jobs back.
    pub(crate) restoring: tokio::sync::Mutex<()>,
    /// Wakes the retention pass when `history.retention` is set, and as
    /// the engine stops.
    pub(crate) retention: Arc<tokio::sync::Notify>,
    /// Held through each retention pass, so a stop waits for it to end.
    pub(crate) retention_pass: tokio::sync::Mutex<()>,
    /// Sent as each job's run starts and once it has ended.
    pub(crate) activity: watch::Sender<()>,
    /// Lines for the engine's log, sent as they happen.
    pub(crate) warnings: broadcast::Sender<String>,
    /// The turns every view takes to read whole.
    pub(crate) rebuilds: crate::views::Rebuilds,
}

/// The running engine. Cloning shares it.
#[derive(Clone)]
pub struct Engine {
    pub(crate) core: Arc<Core>,
    pub(crate) default_queue: QueueId,
}

impl Core {
    fn new(shared: Shared, kick: mpsc::UnboundedSender<()>) -> Self {
        Self {
            warnings: shared.jobs.warnings.clone(),
            shared,
            running: Mutex::new(BTreeMap::new()),
            kick,
            is_stopping: AtomicBool::new(false),
            batches: tokio::sync::RwLock::default(),
            stop_asked: watch::Sender::new(None),
            stopping: tokio::sync::Mutex::default(),
            adding: tokio::sync::Mutex::default(),
            restoring: tokio::sync::Mutex::default(),
            retention: Arc::default(),
            retention_pass: tokio::sync::Mutex::default(),
            activity: watch::Sender::new(()),
            rebuilds: crate::views::Rebuilds::new(),
        }
    }
}

impl Engine {
    /// Recovers jobs a previous run left mid-transfer and starts scheduling.
    /// `settings` are the built-in defaults, under `layers`.
    pub async fn start(ports: Ports, settings: Settings, layers: Layers) -> Result<Self, AppError> {
        check_defaults(&settings)?;
        let jobs = Jobs::new(ports.state, ports.events, ports.clock);
        let jobs = Arc::new(jobs.with_data_folder(Arc::clone(&ports.storage)));
        let settings = LiveSettings::load(&jobs, settings, layers).await?;
        let default_queue = default_queue(&jobs).await?;
        let started = finish_owed_work(&jobs, &*ports.storage, &settings.get()).await?;
        requeue_interrupted(&jobs).await?;
        network_input::fail_saved(&jobs, &*ports.drives).await?;
        regain_unknown(&jobs, &settings.get()).await?;
        let (kick, kicks) = mpsc::unbounded_channel();
        limits::configure(&jobs, &settings).await?;
        let shared = Shared {
            caps: ConnectionCaps::new(&settings.get(), Arc::clone(&jobs.clock)),
            contexts: Contexts::new(ports.credentials, &jobs),
            jobs,
            storage: ports.storage,
            protocols: ports.protocols.into_iter().map(Gateway::new).collect(),
            settings,
            checkpointer: Checkpointer::default(),
            net_env: ports.net_env,
            drives: ports.drives,
            random: ports.random,
            verifiers: ports.verifiers,
            plugins: ports.plugins,
            naming: tokio::sync::Mutex::default(),
            queues: tokio::sync::Mutex::default(),
            placing: tokio::sync::Mutex::default(),
            removals: Removals::default(),
            owed_at_start: started.owed,
            announcing: Arc::new(Announcing::new(ports.trackers)),
            logins: Logins::new(),
        };
        let core = Arc::new(Core::new(shared, kick));
        let warnings = crate::start_warning::lines(started.warnings, &core.shared.settings.get());
        warnings.for_each(|warning| drop(core.warnings.send(warning)));
        link_logins::at_start(&core.shared).await?;
        run_beside(&core, kicks, default_queue);
        core.kick();
        Ok(Self { core, default_queue })
    }

    /// The engine's warnings, one line each, for the process that runs it
    /// to write to its log. The first call holds every line since the
    /// engine was created, up to the last `WARNINGS_KEPT`; a later call
    /// holds the lines from then on.
    pub fn warnings(&self) -> broadcast::Receiver<String> {
        let first = self
            .core
            .shared
            .jobs
            .first_warnings
            .lock()
            .expect("first warnings lock")
            .take();
        first.unwrap_or_else(|| self.core.warnings.subscribe())
    }

    /// Writes `warning` to the engine's log; with no writer listening, it is lost.
    pub(crate) fn warn(&self, warning: String) {
        let _ = self.core.warnings.send(warning);
    }

    /// Whether a verifier computes `algorithm`, so checksums in it are enforced.
    pub fn supports(&self, algorithm: &Algorithm) -> bool {
        let verifiers = &self.core.shared.verifiers;
        verifiers
            .iter()
            .any(|verifier| verifier.algorithms().contains(algorithm))
    }

    pub fn settings(&self) -> SettingsView {
        self.core.shared.settings.view()
    }

    /// Puts `keys`, or every setting but the category lists and `welcome.version`, back to its default.
    pub async fn reset_settings(&self, keys: Option<Vec<String>>) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let before = self.download_limit();
        let kept = self.retention();
        let next = shared.settings.reset(&shared.jobs, keys).await?;
        shared.caps.sync(&shared.settings);
        limits::sync(shared, before);
        self.recheck_retention_if_changed(kept);
        Ok(next)
    }

    /// Applies `patch` to the settings, or changes nothing if any value is invalid.
    pub async fn patch_settings(&self, patch: &SettingsPatch) -> Result<SettingsView, AppError> {
        let shared = &self.core.shared;
        let before = self.download_limit();
        let kept = self.retention();
        let next = shared
            .settings
            .patch(&shared.jobs, shared.storage.as_ref(), patch)
            .await?;
        shared.caps.sync(&shared.settings);
        limits::sync(shared, before);
        self.recheck_retention_if_changed(kept);
        Ok(next)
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

    pub(crate) fn lock_running(&self) -> std::sync::MutexGuard<'_, BTreeMap<JobId, Running>> {
        self.running.lock().expect("running jobs lock")
    }
}

/// Starts the tasks that run beside the engine's calls: scheduling on each
/// kick, the retention pass, checkpointing, retrying an owed scrub, and the
/// scrub soon after a commit that marks it owed.
fn run_beside(core: &Arc<Core>, kicks: mpsc::UnboundedReceiver<()>, default_queue: QueueId) {
    tokio::spawn(schedule::on_kick(Arc::downgrade(core), kicks));
    tokio::spawn(retention::run(Arc::downgrade(core), default_queue));
    let interval = core.shared.settings.get().checkpoint_interval;
    tokio::spawn(checkpoint::run(Arc::downgrade(core), interval));
    tokio::spawn(link_logins::scrub::run(Arc::downgrade(core), interval));
    let asked = core.shared.jobs.scrub_asked.subscribe();
    tokio::spawn(link_logins::scrub::soon(Arc::downgrade(core), asked));
}

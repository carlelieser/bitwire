//! What the job actors share.

use std::sync::Arc;

use bw_core::locator::{Handles, Locator};
use bw_core::path::TargetPath;
use bw_core::ports::{DrivesPort, JobRecord, NetEnvPort, RandomPort, StoragePort, VerifyPort};

use crate::AppError;
use crate::caps::ConnectionCaps;
use crate::checkpoint::Checkpointer;
use crate::contexts::Contexts;
use crate::gateway::Gateway;
use crate::jobs::Jobs;
use crate::link_logins::Logins;
use crate::owed_work::OwedAtStart;
use crate::removals::Removals;
use crate::settings::{LiveSettings, ProxyPassword};
use crate::torrent::Announcing;

/// What the job actors share.
pub(crate) struct Shared {
    pub jobs: Arc<Jobs>,
    pub storage: Arc<dyn StoragePort>,
    pub protocols: Vec<Gateway>,
    pub settings: LiveSettings,
    pub proxy_password: ProxyPassword,
    pub checkpointer: Checkpointer,
    pub caps: ConnectionCaps,
    pub net_env: Arc<dyn NetEnvPort>,
    pub drives: Arc<dyn DrivesPort>,
    pub random: Arc<dyn RandomPort>,
    pub verifiers: Vec<Arc<dyn VerifyPort>>,
    pub contexts: Contexts,
    pub plugins: Arc<dyn bw_core::ports::PluginsPort>,
    /// Held from picking a job's file name to storing it, so no two jobs
    /// pick one name: by `job.add`, by `job.update`, and by an attempt's
    /// plan. Taken after `adding`, never before it. Held only across state
    /// reads and writes and local file checks, never a probe or a halt.
    pub naming: tokio::sync::Mutex<()>,
    /// Held from reading a queue record to storing it, so a reorder, an
    /// edit, and a removal never undo each other.
    pub queues: tokio::sync::Mutex<()>,
    /// Held from judging a verified job's checksums to storing the verdict,
    /// and while `job.update` changes a checksum, so a file is never placed
    /// against checksums older than the job's.
    pub placing: tokio::sync::Mutex<()>,
    pub removals: Removals,
    pub announcing: Arc<Announcing>,
    /// What this start did with the file work removals still owed.
    pub owed_at_start: OwedAtStart,
    /// The logins stored links held: those left, and the scrub owed.
    pub logins: Logins,
}

impl Shared {
    /// The adapter with the strongest claim on the job's input.
    pub fn protocol_for(&self, job: &JobRecord) -> Option<Gateway> {
        self.protocol_for_input(&job.input)
    }

    pub fn protocol_for_input(&self, input: &Locator) -> Option<Gateway> {
        let claims = self
            .protocols
            .iter()
            .map(|protocol| (protocol.handles(input), protocol));
        let (claim, protocol) = claims.max_by_key(|(claim, _)| *claim)?;
        (claim != Handles::No).then(|| protocol.clone())
    }

    pub fn target(&self, job: &JobRecord, file_name: &str) -> Result<TargetPath, AppError> {
        let settings = self.settings.get();
        let folder = job.directory.as_ref().unwrap_or(&settings.default_dir);
        TargetPath::new(folder.join(file_name)).map_err(AppError::from)
    }
}

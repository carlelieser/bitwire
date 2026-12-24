//! What every torrent's announces share in one run of the engine: the
//! tracker port, the peer id, each torrent's key, the cap on announces in
//! flight, and what each running torrent's trackers last said.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bw_core::ids::JobId;
use bw_core::ports::TrackerPort;
use tokio::sync::Semaphore;

use super::view::TrackerView;

/// The most announces in flight at once, over every torrent.
pub(crate) const MAX_ANNOUNCES_IN_FLIGHT: usize = 8;

/// Identifies this client to trackers as software, never as a person or
/// a machine (Azureus style, BEP 20); the rest of the id is random.
const PEER_ID_PREFIX: &[u8; 8] = b"-BW0000-";

pub(crate) struct Announcing {
    pub tracker: Arc<dyn TrackerPort>,
    /// Random once per run of the engine.
    pub peer_id: [u8; 20],
    pub permits: Arc<Semaphore>,
    /// Random once per torrent and run, kept across its attempts.
    keys: Mutex<HashMap<JobId, u32>>,
    views: Mutex<HashMap<JobId, Vec<TrackerView>>>,
}

impl Announcing {
    pub fn new(tracker: Arc<dyn TrackerPort>) -> Self {
        let mut peer_id = [0; 20];
        peer_id[..8].copy_from_slice(PEER_ID_PREFIX);
        peer_id[8..].fill_with(|| fastrand::alphanumeric() as u8);
        Self {
            tracker,
            peer_id,
            permits: Arc::new(Semaphore::new(MAX_ANNOUNCES_IN_FLIGHT)),
            keys: Mutex::default(),
            views: Mutex::default(),
        }
    }

    pub fn key(&self, job: JobId) -> u32 {
        let mut keys = self.keys.lock().expect("announce keys lock");
        *keys.entry(job).or_insert_with(|| fastrand::u32(..))
    }

    /// What the trackers of `job` said while it runs; `None` otherwise.
    pub fn view(&self, job: JobId) -> Option<Vec<TrackerView>> {
        self.views.lock().expect("tracker views lock").get(&job).cloned()
    }

    pub fn show(&self, job: JobId, views: Vec<TrackerView>) {
        self.views.lock().expect("tracker views lock").insert(job, views);
    }

    /// The job's session left: its trackers are not being asked.
    pub fn forget(&self, job: JobId) {
        self.views.lock().expect("tracker views lock").remove(&job);
    }
}

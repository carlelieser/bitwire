//! The record a job starts from: queued, with nothing done and nothing of
//! its own, which a caller changes only where its job differs.

use std::path::PathBuf;

use super::{JobConflict, JobRecord};
use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::locator::Locator;
use crate::path::ConflictPolicy;
use crate::time::Timestamp;
use crate::torrent::{SeedLimit, SwarmOptions};

/// Everything of a queued job but its id, queue, and input, which
/// [`JobRecord::queued`] puts in place of these placeholders. Its options
/// are their types' defaults, written out because `Default` is not const.
const NOTHING_DONE: JobRecord = JobRecord {
    id: JobId::from_parts(0, 0),
    queue: QueueId::from_parts(0, 0),
    input: Locator::File(PathBuf::new()),
    name: String::new(),
    state: State::Queued,
    directory: None,
    total_bytes: None,
    completed_bytes: 0,
    created_at: Timestamp(0),
    completed_at: None,
    completion: None,
    ages_from: None,
    ageing_at: None,
    error_message: None,
    error_detail: None,
    error_challenge: None,
    context_revision: 0,
    disk_full: None,
    mime: None,
    has_ranges: None,
    started_at: None,
    retry_at: None,
    elapsed_seconds: 0,
    position: 0,
    checksums: Vec::new(),
    mismatch_restarts: 0,
    max_connections: None,
    download_limit: None,
    ignores_content_digest: false,
    has_seen_content_digest: false,
    category: String::new(),
    is_category_chosen: false,
    is_folder_by_category: false,
    folder_kept: None,
    is_file_replaced: false,
    is_private_download: false,
    seeding: None,
    swarm: SwarmOptions {
        seed_ratio: SeedLimit::Default,
        seed_time: SeedLimit::Default,
        upload_limit: None,
        is_sequential: false,
    },
    conflict: JobConflict {
        policy: ConflictPolicy::Rename,
        unknown: None,
    },
};

impl JobRecord {
    /// A queued job for `input` that has done nothing yet: no name, folder,
    /// options, or category, created at time zero, first in its queue.
    pub fn queued(id: JobId, queue: QueueId, input: Locator) -> Self {
        Self {
            id,
            queue,
            input,
            ..NOTHING_DONE
        }
    }
}

//! The record a job starts from: queued, with nothing done and nothing of
//! its own, which a caller changes only where its job differs.

use super::JobRecord;
use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::locator::Locator;
use crate::time::Timestamp;

impl JobRecord {
    /// A queued job for `input` that has done nothing yet: no name, folder,
    /// options, or category, created at time zero, first in its queue.
    #[expect(
        clippy::too_many_lines,
        reason = "one line per field: the record has more fields than the limit has lines"
    )]
    pub fn queued(id: JobId, queue: QueueId, input: Locator) -> Self {
        Self {
            id,
            queue,
            name: String::new(),
            input,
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
            swarm: Default::default(),
            conflict: Default::default(),
        }
    }
}

//! The record a new job starts from, before `job.add` gives it a name,
//! folder, and options.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;

use crate::contexts::FIRST_REVISION;

/// A queued job that has done nothing yet, with nothing of its own.
pub(crate) fn untouched(id: JobId, queue: QueueId, input: Locator) -> JobRecord {
    JobRecord {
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
        context_revision: FIRST_REVISION,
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
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
        category: String::new(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
    }
}

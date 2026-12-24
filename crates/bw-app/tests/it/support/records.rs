//! Job records as a store would hold them, for tests that put one there
//! before the engine starts.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;

use super::URL;

/// A job in `queue` that a previous run left `Active`.
pub fn active_job(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 2),
        queue,
        name: "file.bin".to_owned(),
        input: Locator::parse(URL).expect("fixture URL"),
        state: State::Active,
        directory: None,
        total_bytes: None,
        completed_bytes: 0,
        created_at: Timestamp(1),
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
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
    }
}

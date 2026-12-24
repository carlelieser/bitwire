//! A job record for tests of its wire view.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;

/// A job in `state` with some of its bytes and nothing else of note.
pub fn record(state: State) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 1),
        queue: QueueId::from_parts(1, 2),
        name: "file.iso".to_owned(),
        input: Locator::parse("https://example.com/file.iso").expect("fixture URL"),
        state,
        directory: None,
        total_bytes: Some(10),
        completed_bytes: 4,
        created_at: Timestamp(1_700_000_000),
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

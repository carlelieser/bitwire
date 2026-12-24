//! A job record for tests of its wire view.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::time::Timestamp;

/// A job in `state` with some of its bytes and nothing else of note.
pub fn record(state: State) -> JobRecord {
    JobRecord {
        name: "file.iso".to_owned(),
        state,
        total_bytes: Some(10),
        completed_bytes: 4,
        created_at: Timestamp(1_700_000_000),
        category: bw_core::category::OTHER.to_owned(),
        ..JobRecord::queued(
            JobId::from_parts(1, 1),
            QueueId::from_parts(1, 2),
            Locator::parse("https://example.com/file.iso").expect("fixture URL"),
        )
    }
}

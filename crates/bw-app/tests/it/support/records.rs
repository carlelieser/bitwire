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
        name: "file.bin".to_owned(),
        state: State::Active,
        created_at: Timestamp(1),
        category: bw_core::category::OTHER.to_owned(),
        ..JobRecord::queued(
            JobId::from_parts(1, 2),
            queue,
            Locator::parse(URL).expect("fixture URL"),
        )
    }
}

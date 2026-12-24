//! The record a new job starts from, before `job.add` gives it a name,
//! folder, and options.

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;

use crate::contexts::FIRST_REVISION;

/// A queued job that has done nothing yet, with nothing of its own.
pub(crate) fn untouched(id: JobId, queue: QueueId, input: Locator) -> JobRecord {
    JobRecord {
        context_revision: FIRST_REVISION,
        ..JobRecord::queued(id, queue, input)
    }
}

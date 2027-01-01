use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::ports::JobSource;

use crate::contexts::FIRST_REVISION;

pub(crate) fn untouched(id: JobId, queue: QueueId, input: Locator) -> JobRecord {
    let mut record = JobRecord::queued(id, queue, input);
    record.source.context_revision = FIRST_REVISION;
    record
}

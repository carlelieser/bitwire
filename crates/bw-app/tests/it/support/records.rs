use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::ports::{JobPlacement, JobSource, JobStatus};
use bw_core::time::Timestamp;

use super::URL;

pub fn active_job(queue: QueueId) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "file.bin".to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 2),
                queue,
                Locator::parse(URL).expect("fixture URL"),
            )
            .source
        },
        status: JobStatus {
            state: State::Active,
            created_at: Timestamp(1),
            ..JobRecord::queued(
                JobId::from_parts(1, 2),
                queue,
                Locator::parse(URL).expect("fixture URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 2),
                queue,
                Locator::parse(URL).expect("fixture URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(1, 2),
            queue,
            Locator::parse(URL).expect("fixture URL"),
        )
    }
}

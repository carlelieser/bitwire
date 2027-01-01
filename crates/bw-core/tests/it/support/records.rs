use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use bw_core::ports::{JobContent, JobPlacement, JobSource, JobStatus};
use bw_core::time::Timestamp;

pub fn record(state: State) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "file.iso".to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 2),
                Locator::parse("https://example.com/file.iso").expect("fixture URL"),
            )
            .source
        },
        status: JobStatus {
            state: state,
            created_at: Timestamp(1_700_000_000),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 2),
                Locator::parse("https://example.com/file.iso").expect("fixture URL"),
            )
            .status
        },
        content: JobContent {
            total_bytes: Some(10),
            completed_bytes: 4,
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 2),
                Locator::parse("https://example.com/file.iso").expect("fixture URL"),
            )
            .content
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 2),
                Locator::parse("https://example.com/file.iso").expect("fixture URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(1, 1),
            QueueId::from_parts(1, 2),
            Locator::parse("https://example.com/file.iso").expect("fixture URL"),
        )
    }
}

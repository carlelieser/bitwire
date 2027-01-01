//! The generator is seeded, so the tests that hold the SQLite store to the
//! memory fake check the same cases every run.

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;

pub struct Draw(pub u64);

impl Draw {
    pub fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let bound = u64::try_from(bound).expect("small");
        usize::try_from(self.0 % bound).expect("small")
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

pub fn job(id: JobId, queue: QueueId) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "a.iso".to_owned(),
            ..JobRecord::queued(
                id,
                queue,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .source
        },
        status: JobStatus {
            created_at: Timestamp(1),
            ..JobRecord::queued(
                id,
                queue,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .status
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                id,
                queue,
                Locator::parse("https://example.com/a.iso").expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            id,
            queue,
            Locator::parse("https://example.com/a.iso").expect("URL"),
        )
    }
}

pub async fn filled(state: &dyn StatePort, queues: &[QueueId], jobs: &[JobRecord]) {
    let mut writes: Vec<StateWrite> = queues
        .iter()
        .map(|&id| {
            StateWrite::PutQueue(QueueRecord {
                id,
                name: id.to_string(),
                max_active: 3,
                directory: None,
                is_paused: false,
                position: 0,
                download_limit: None,
            })
        })
        .collect();
    writes.extend(jobs.iter().cloned().map(StateWrite::put_job));
    state.commit(writes).await.expect("commit");
}

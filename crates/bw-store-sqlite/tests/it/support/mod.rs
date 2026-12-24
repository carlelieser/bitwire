//! What the store's tests share: a seeded generator, so the tests that
//! hold the SQLite store to the memory fake check the same cases every
//! run, and jobs.

use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;

/// A seeded xorshift generator.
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

/// A queued job of unknown size in `queue`, added at 1, named `a.iso`;
/// callers set its name and input.
pub fn job(id: JobId, queue: QueueId) -> JobRecord {
    JobRecord {
        id,
        queue,
        name: "a.iso".to_owned(),
        input: Locator::parse("https://example.com/a.iso").expect("URL"),
        state: State::Queued,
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
        category: bw_core::category::OTHER.to_owned(),
        is_category_chosen: false,
        is_folder_by_category: false,
        folder_kept: None,
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
    }
}

/// Puts `queues`, then `jobs`, in one commit.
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

use std::time::Instant;

use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{
    JobContent, JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, ResourceRecord, StatePort,
    StateWrite,
};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::bench;

const RESOURCES: u64 = 4;
/// A Roaring map for a large file is a few KiB.
const MAP_LEN: usize = 4096;

fn job(completed_bytes: u64) -> JobRecord {
    JobRecord {
        source: JobSource {
            name: "bench.iso".into(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 1),
                Locator::parse("https://example.com/bench.iso").expect("URL"),
            )
            .source
        },
        status: JobStatus {
            state: State::Active,
            created_at: Timestamp(1_700_000_000),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 1),
                Locator::parse("https://example.com/bench.iso").expect("URL"),
            )
            .status
        },
        content: JobContent {
            total_bytes: Some(1 << 33),
            completed_bytes: completed_bytes,
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 1),
                Locator::parse("https://example.com/bench.iso").expect("URL"),
            )
            .content
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(1, 1),
                QueueId::from_parts(1, 1),
                Locator::parse("https://example.com/bench.iso").expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(1, 1),
            QueueId::from_parts(1, 1),
            Locator::parse("https://example.com/bench.iso").expect("URL"),
        )
    }
}

fn checkpoint(completed_bytes: u64) -> Vec<StateWrite> {
    let fill = u8::try_from(completed_bytes % 251).expect("below 251");
    let maps = (0..RESOURCES).map(|n| StateWrite::PutSegmentMap {
        resource: ResourceId::from_parts(n, 1),
        map: vec![fill; MAP_LEN],
    });
    std::iter::once(StateWrite::put_job(job(completed_bytes)))
        .chain(maps)
        .collect()
}

fn setup(store: &SqliteStore, runtime: &tokio::runtime::Runtime) {
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let mut writes = vec![StateWrite::PutQueue(queue), StateWrite::put_job(job(0))];
    writes.extend((0..RESOURCES).map(|n| {
        StateWrite::PutResource(ResourceRecord {
            id: ResourceId::from_parts(n, 1),
            job: JobId::from_parts(1, 1),
            name: format!("part-{n}"),
            size: None,
            validator: None,
        })
    }));
    runtime.block_on(store.commit(writes)).expect("setup");
}

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("runtime");
    let dir = tempfile::tempdir().expect("temp dir");
    let store = SqliteStore::open(&dir.path().join("bench.db")).expect("open");
    setup(&store, &runtime);
    let mut round = 0;
    bench::per_run("store/checkpoint_x100", || {
        let started = Instant::now();
        for _ in 0..100 {
            round += 1;
            runtime.block_on(store.commit(checkpoint(round))).expect("commit");
        }
        started.elapsed()
    });
    bench::per_iteration("store/job_lookup", 2_000, || {
        runtime
            .block_on(store.job(JobId::from_parts(1, 1)))
            .expect("lookup");
    });
}

// Expected missing ranges are lists that sometimes hold one range.
#![allow(clippy::single_range_in_vec_init)]

use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, body, folder};
use bw_app::AddJob;
use bw_core::ids::{JobId, QueueId, ResourceId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::TargetPath;
use bw_core::ports::{
    JobRecord, Preallocate, QueueRecord, ResourceRecord, StatePort, StateWrite, StoragePort,
};
use bw_core::segment::SegmentMap;
use bw_core::time::Timestamp;
use bw_core::validator::Validator;
use bw_testkit::fakes::{MemoryState, MemoryStorage};

const RESOURCE: ResourceId = ResourceId::from_parts(1, 3);

fn target() -> TargetPath {
    TargetPath::new(folder().join("file.bin")).expect("absolute")
}

#[tokio::test(start_paused = true)]
async fn a_running_job_stores_its_segment_map_as_it_goes() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::gated_at(2 * BLOCK)).await;
    let job = fixture
        .engine
        .add(AddJob {
            input: Locator::parse(URL).expect("fixture URL"),
            directory: None,
            queue: None,
        })
        .await
        .expect("add");

    let running = fixture
        .wait_for(job.id, |job| job.completed_bytes == 2 * BLOCK)
        .await;

    assert_eq!(
        running.state,
        State::Active,
        "checkpoints come while the job runs, not when it stops"
    );
    let resource = state.resources(job.id).await.expect("resources")[0].id;
    let stored = state
        .segment_map(resource)
        .await
        .expect("read")
        .expect("a stored map");
    let map = SegmentMap::decode(4 * BLOCK, &stored).expect("decodes");
    assert_eq!(map.missing(), vec![2 * BLOCK..4 * BLOCK]);
}

fn default_queue() -> QueueRecord {
    QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Default".to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

/// A job a crash left active, halfway through.
fn active_job(queue: QueueId) -> JobRecord {
    JobRecord {
        id: JobId::from_parts(1, 2),
        queue,
        name: "file.bin".to_owned(),
        input: Locator::parse(URL).expect("fixture URL"),
        state: State::Active,
        directory: None,
        total_bytes: Some(4 * BLOCK),
        completed_bytes: 2 * BLOCK,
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
        is_file_replaced: false,
        seeding: None,
        swarm: Default::default(),
        conflict: Default::default(),
    }
}

/// The records of a job a crash left active, with blocks 0 and 2 stored.
fn interrupted_records(map: &SegmentMap) -> (JobId, Vec<StateWrite>) {
    let queue = default_queue();
    let job = active_job(queue.id);
    let resource = ResourceRecord {
        id: RESOURCE,
        job: job.id,
        name: "file.bin".to_owned(),
        size: Some(4 * BLOCK),
        validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
    };
    let writes = vec![
        StateWrite::PutQueue(queue.clone()),
        StateWrite::PutSetting {
            key: "queues.default".to_owned(),
            value: queue.id.to_string(),
        },
        StateWrite::put_job(job.clone()),
        StateWrite::PutResource(resource),
        StateWrite::PutSegmentMap {
            resource: RESOURCE,
            map: map.encode(),
        },
    ];
    (job.id, writes)
}

/// A job a crash left with blocks 0 and 2 on disk and in its stored map.
async fn seed_interrupted(state: &MemoryState, storage: &MemoryStorage) -> JobId {
    let mut map = SegmentMap::new(4 * BLOCK).expect("map");
    let part = storage
        .prepare(&target(), Some(4 * BLOCK), Preallocate::Auto)
        .await
        .expect("prepare");
    for block in [0, 2] {
        let range = block * BLOCK..(block + 1) * BLOCK;
        map.mark_complete(range.clone());
        let bytes = body()
            .slice(usize::try_from(range.start).expect("small")..usize::try_from(range.end).expect("small"));
        storage.write_at(&part, range.start, bytes).await.expect("write");
    }
    storage.close(part).await.expect("close");
    let (job, writes) = interrupted_records(&map);
    state.commit(writes).await.expect("seed");
    job
}

#[tokio::test(start_paused = true)]
async fn a_restarted_engine_fetches_only_the_blocks_its_map_is_missing() {
    let (state, storage) = (
        Arc::new(MemoryState::default()),
        Arc::new(MemoryStorage::default()),
    );
    let job = seed_interrupted(&state, &storage).await;

    let setup = Setup {
        state,
        storage,
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    fixture.wait_for_state(job, State::Complete).await;
    assert_eq!(
        fixture.protocol.opens(),
        vec![BLOCK..2 * BLOCK, 3 * BLOCK..4 * BLOCK]
    );
    assert_eq!(
        fixture.storage.file(&folder().join("file.bin")).as_deref(),
        Some(&body()[..])
    );
}

#[tokio::test(start_paused = true)]
async fn an_engine_with_nothing_running_never_wakes_to_checkpoint() {
    let setup = Setup::default();
    let woke = setup.woke.clone();
    let _fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    crate::support::idle().await;
    let before = *woke.borrow();

    // A thousand checkpoint intervals of the fixture's settings.
    tokio::time::advance(std::time::Duration::from_secs(1)).await;
    crate::support::idle().await;

    assert_eq!(
        *woke.borrow(),
        before,
        "the engine woke with no job to checkpoint"
    );
}

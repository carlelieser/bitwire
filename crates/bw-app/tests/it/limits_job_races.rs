//! F-2.4: a change to a job's limit or queue that lands while its transfer
//! joins the limiter holds for the whole attempt. The store holds the
//! transfer's read of the job once read, the change is made, and only
//! then does the transfer go on with what it read.

use std::sync::Arc;

use crate::support::flowing::Flowing;
use crate::support::gated_state::GatedState;
use crate::support::idle;
use crate::support::limited::{Limited, settings};
use bw_app::{AddJob, Engine, JobChange, NewJob, NewQueue, Placement};
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_testkit::fakes::MemoryState;
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";
const LENGTH: u64 = 960_000;
const SLOW: u64 = 1_000;

/// An engine whose job, in `queue` with its own `limit`, has probed and
/// whose transfer's read of the job record waits at the store's hold.
async fn joining(limit: Option<u64>, queue_limit: Option<u64>) -> (Limited, Arc<GatedState>, JobId) {
    let state = Arc::new(GatedState::new(Arc::new(MemoryState::default())));
    let protocol = Flowing::default().serving(A, LENGTH);
    let fixture = Limited::start_over(protocol, settings(2), Arc::clone(&state)).await;
    let queue = match queue_limit {
        Some(limit) => Some(limited_queue(&fixture.engine, limit).await),
        None => None,
    };
    fixture.protocol.hold_probes();
    let job = AddJob {
        input: Locator::parse(A).expect("fixture URL"),
        directory: None,
        queue,
    };
    let new = NewJob {
        download_limit: limit,
        ..NewJob::from(job)
    };
    let id = fixture.engine.add(new).await.expect("add").id;
    fixture.protocol.probe_held().await;
    state.hold_next_job_read();
    fixture.protocol.release_probes();
    state.read_held().await;
    (fixture, state, id)
}

async fn limited_queue(engine: &Engine, limit: u64) -> QueueId {
    let new = NewQueue {
        name: "Limited".to_owned(),
        max_active: 4,
        directory: None,
        download_limit: Some(limit),
    };
    engine.create_queue(new).await.expect("create").id
}

/// Lets the held read go once the engine has done all it can.
async fn release_when_idle(state: &GatedState) -> Instant {
    idle().await;
    state.release();
    Instant::now()
}

#[tokio::test(start_paused = true)]
async fn a_limit_cleared_as_the_transfer_joins_is_gone_for_the_attempt() {
    let (fixture, state, id) = joining(Some(SLOW), None).await;
    let change = JobChange {
        download_limit: Some(None),
        ..JobChange::default()
    };

    let (updated, released) = tokio::join!(fixture.engine.update_job(id, change), release_when_idle(&state));

    assert_eq!(updated.expect("update").download_limit, None);
    assert_eq!(
        fixture.completed(id, A).await,
        released,
        "nothing waited for the old limit"
    );
}

#[tokio::test(start_paused = true)]
async fn a_move_as_the_transfer_joins_holds_for_the_attempt() {
    let (fixture, state, id) = joining(None, Some(SLOW)).await;
    let default = fixture.engine.default_queue();
    let ids = [id];

    let (moved, released) = tokio::join!(
        fixture.engine.move_jobs(&ids, default, Placement::Bottom),
        release_when_idle(&state)
    );

    assert_eq!(moved.expect("move").done[0].queue, default);
    assert_eq!(
        fixture.completed(id, A).await,
        released,
        "nothing waited for the old queue's limit"
    );
}

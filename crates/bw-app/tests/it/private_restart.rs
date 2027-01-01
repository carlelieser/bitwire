use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::{AddJob, Batch, NewJob};
use bw_core::api::add::AddStart;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    AdapterFailure, DomainEvent, JobPlacement, JobRecord, JobSource, JobStatus, QueueRecord, Retry,
    StatePort, StateWrite,
};
use bw_testkit::fakes::MemoryState;

fn private() -> NewJob {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        is_private_download: true,
        ..add.into()
    }
}

async fn stored(state: &MemoryState, id: JobId) -> JobRecord {
    state.job(id).await.expect("read").expect("stored")
}

#[tokio::test(start_paused = true)]
async fn a_failed_private_job_is_private_after_a_restart_and_retry_finishes_it() {
    let state = Arc::new(MemoryState::default());
    let first = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let refused = AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403");
    first.protocol.fail_next_probe(refused);
    let id = first.engine.add(private()).await.expect("add").id;
    first
        .wait_for(id, |job| matches!(job.status.state, State::Failed(_)))
        .await;
    first.engine.stop().await;

    let restarted = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;

    assert!(stored(&state, id).await.placement.is_private_download);
    restarted.engine.retry(id, false).await.expect("retry");
    let is_removed = |event: &DomainEvent| matches!(event, DomainEvent::JobRemoved { job } if *job == id);
    let events = &restarted.events;
    restarted
        .until("the retried job's end", || events.events().iter().any(is_removed))
        .await;
    assert_eq!(state.job(id).await.expect("read"), None);
}

#[tokio::test(start_paused = true)]
async fn paused_and_queued_private_jobs_are_private_after_a_restart() {
    let state = Arc::new(MemoryState::default());
    let first = Fixture::start_on(Arc::clone(&state), GatedProtocol::held()).await;
    let paused = Batch {
        start: AddStart::Paused,
        ..Batch::default()
    };
    let paused = first
        .engine
        .add_batch(vec![private()], paused)
        .await
        .expect("add");
    let queued = first.engine.add(private()).await.expect("add").id;
    first.engine.stop().await;

    let restarted = Fixture::start_on(Arc::clone(&state), GatedProtocol::held()).await;

    for id in [paused.jobs[0].id, queued] {
        assert!(
            stored(&state, id).await.placement.is_private_download,
            "{id} is ordinary now"
        );
    }
    drop(restarted);
}

async fn planted(state: &MemoryState, jobs: &[JobRecord]) {
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let mut writes = vec![StateWrite::PutQueue(queue)];
    writes.extend(jobs.iter().cloned().map(StateWrite::put_job));
    state.commit(writes).await.expect("plant");
}

fn complete(n: u64, is_private: bool) -> JobRecord {
    JobRecord {
        status: JobStatus {
            state: State::Complete,
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse(URL).expect("URL"),
            )
            .status
        },
        source: JobSource {
            name: "file.bin".to_owned(),
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse(URL).expect("URL"),
            )
            .source
        },
        placement: JobPlacement {
            category: bw_core::category::OTHER.to_owned(),
            is_private_download: is_private,
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse(URL).expect("URL"),
            )
            .placement
        },
        ..JobRecord::queued(
            JobId::from_parts(n, u128::from(n)),
            QueueId::from_parts(1, 1),
            Locator::parse(URL).expect("URL"),
        )
    }
}

#[tokio::test(start_paused = true)]
async fn a_finished_private_row_is_deleted_as_the_engine_starts() {
    let state = Arc::new(MemoryState::default());
    let (finished, kept) = (complete(1, true), complete(2, false));
    planted(&state, &[finished.clone(), kept.clone()]).await;

    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::held()).await;

    assert_eq!(
        state.job(finished.id).await.expect("read"),
        None,
        "the row outlived the start"
    );
    assert_eq!(stored(&state, kept.id).await.status.state, State::Complete);
    drop(fixture);
}

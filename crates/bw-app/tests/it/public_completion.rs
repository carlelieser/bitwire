use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::AddJob;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{
    DomainEvent, JobPlacement, JobRecord, JobRetention, JobSource, JobStatus, QueueRecord, StatePort,
    StateWrite,
};
use bw_testkit::fakes::MemoryState;

const HOST: &str = "https://example.com:443";

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_public_job_keeps_its_row_and_place_once_complete() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    let job = fixture.engine.job(id).await.expect("the row stays");
    assert_eq!(job.retention.completion, Some(1));
    let is_removed = |event: &DomainEvent| matches!(event, DomainEvent::JobRemoved { job } if *job == id);
    assert!(!fixture.events.events().iter().any(is_removed));
}

#[tokio::test(start_paused = true)]
async fn a_public_job_teaches_its_host_a_connection_count() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let id = fixture.engine.add(add()).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;

    let profile = fixture.state.host_profile(HOST).await.expect("read");
    assert!(profile.is_some(), "the host's profile is written");
}

async fn planted(state: &MemoryState, job: JobRecord) {
    let queue = QueueRecord {
        id: job.queue,
        name: "Main".to_owned(),
        max_active: 3,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    };
    let writes = vec![StateWrite::PutQueue(queue), StateWrite::put_job(job)];
    state.commit(writes).await.expect("plant");
}

fn complete(n: u64) -> JobRecord {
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
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse(URL).expect("URL"),
            )
            .placement
        },
        retention: JobRetention {
            completion: Some(n),
            ..JobRecord::queued(
                JobId::from_parts(n, u128::from(n)),
                QueueId::from_parts(1, 1),
                Locator::parse(URL).expect("URL"),
            )
            .retention
        },
        ..JobRecord::queued(
            JobId::from_parts(n, u128::from(n)),
            QueueId::from_parts(1, 1),
            Locator::parse(URL).expect("URL"),
        )
    }
}

#[tokio::test(start_paused = true)]
async fn a_complete_public_job_stays_through_a_start() {
    let state = Arc::new(MemoryState::default());
    let job = complete(7);
    planted(&state, job.clone()).await;

    let fixture = Fixture::start_on(state, GatedProtocol::held()).await;

    let kept = fixture.engine.job(job.id).await.expect("kept");
    assert_eq!(kept.status.state, State::Complete);
}

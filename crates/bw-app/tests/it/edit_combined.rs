//! FEATURES, Job editor: one `job.update` that changes several parts of a
//! job applies them all, or none when one fails.

use std::sync::Arc;

use crate::support::flowing::Flowing;
use crate::support::gated_state::GatedState;
use crate::support::limited::{Limited, assert_rate, settings};
use bw_app::{AddJob, AppError, Engine, JobChange, NewJob, NewQueue, RequestChange};
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, StatePort, StateWrite};
use bw_core::request::{Credentials, Login, Secret};
use bw_testkit::fakes::MemoryState;
use tokio::time::Instant;

const A: &str = "https://example.com/a.bin";

async fn queue(engine: &Engine, name: &str, download_limit: Option<u64>) -> QueueId {
    let new = NewQueue {
        name: name.to_owned(),
        max_active: 4,
        directory: None,
        download_limit,
    };
    engine.create_queue(new).await.expect("create").id
}

async fn add(engine: &Engine, queue: QueueId, download_limit: Option<u64>) -> JobId {
    let job = AddJob {
        input: Locator::parse(A).expect("fixture URL"),
        directory: None,
        queue: Some(queue),
    };
    let new = NewJob {
        download_limit,
        ..NewJob::from(job)
    };
    engine.add(new).await.expect("add").id
}

fn updates(fixture: &Limited, id: JobId) -> usize {
    let seen = fixture.events.seen.lock().expect("events");
    let updated = seen
        .iter()
        .filter(|event| matches!(event, DomainEvent::JobUpdated { job, .. } if *job == id));
    updated.count()
}

#[tokio::test(start_paused = true)]
async fn a_change_of_several_parts_applies_them_all() {
    let fixture = Limited::start(Flowing::default().serving(A, 1_000), settings(2)).await;
    let held = queue(&fixture.engine, "Held", None).await;
    fixture.engine.pause_queue(held).await.expect("pause");
    let other = queue(&fixture.engine, "Other", None).await;
    fixture.engine.pause_queue(other).await.expect("pause");
    let id = add(&fixture.engine, held, None).await;
    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        queue: Some(other),
        max_connections: Some(Some(3)),
        download_limit: Some(Some(16_000)),
        ..JobChange::default()
    };

    let updated = fixture.engine.update_job(id, change).await.expect("update");

    assert_eq!(updated.name, "renamed.bin");
    assert_eq!(updated.queue, other);
    assert_eq!(updated.max_connections, Some(3));
    assert_eq!(updated.download_limit, Some(16_000));
    assert_eq!(fixture.engine.job(id).await.expect("job"), updated);
    assert!(updates(&fixture, id) > 0, "clients were told");
}

#[tokio::test(start_paused = true)]
async fn a_change_whose_move_fails_applies_nothing() {
    const LIMIT: u64 = 16_000;
    const HELD: u64 = 16_000;
    const LENGTH: u64 = HELD + 30 * LIMIT;
    let state = Arc::new(GatedState::new(Arc::new(MemoryState::default())));
    let protocol = Flowing::default().serving(A, LENGTH);
    let fixture = Limited::start_over(protocol, settings(1), Arc::clone(&state)).await;
    let other = queue(&fixture.engine, "Other", None).await;
    state.refuse_batches_with(move |write| matches!(write, StateWrite::PutJob(job) if job.queue == other));
    fixture.protocol.hold_after(HELD);
    let id = add(&fixture.engine, fixture.engine.default_queue(), Some(LIMIT)).await;
    fixture.stopped().await;
    let before = (fixture.engine.job(id).await.expect("job"), updates(&fixture, id));
    let change = JobChange {
        queue: Some(other),
        download_limit: Some(None),
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    assert!(refused.is_err(), "{refused:?}");
    let after = (fixture.engine.job(id).await.expect("job"), updates(&fixture, id));
    assert_eq!(after, before, "the record and what clients were told");
    let released = Instant::now();
    fixture.protocol.release();
    assert_rate(LENGTH - HELD, fixture.completed(id, A).await - released, LIMIT);
}

#[tokio::test(start_paused = true)]
async fn a_change_whose_credentials_may_not_go_to_its_link_applies_nothing() {
    const PLAIN: &str = "http://example.com/a.bin";
    let fixture = Limited::start(Flowing::default().serving(PLAIN, 1_000), settings(2)).await;
    fixture.protocol.hold_after(500);
    let job = AddJob {
        input: Locator::parse(PLAIN).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(NewJob::from(job)).await.expect("add").id;
    fixture.stopped().await;
    let before = (fixture.engine.job(id).await.expect("job"), updates(&fixture, id));
    let credentials = Credentials {
        login: Login::Password {
            user_name: Secret::new("ann"),
            password: Secret::new("pa55"),
        },
        can_send_unencrypted: false,
    };
    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        max_connections: Some(Some(3)),
        request: RequestChange {
            credentials: Some(Some(credentials)),
            ..RequestChange::default()
        },
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    let Err(AppError::RequestOption(refusal)) = refused else {
        panic!("credentials for an http link are taken: {refused:?}");
    };
    assert_eq!(refusal.field.name(), "credentials");
    let after = (fixture.engine.job(id).await.expect("job"), updates(&fixture, id));
    assert_eq!(after, before, "the record and what clients were told");
    assert_eq!(fixture.state.request_context(id).await.expect("read"), None);
    fixture.protocol.release();
    // Still running, not left paused by the refused move.
    fixture.completed(id, PLAIN).await;
}

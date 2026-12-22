//! FEATURES, Job editor: one `job.update` that changes several parts of a
//! job applies them all.

mod support;

use bw_app::{AddJob, Engine, JobChange, NewJob, NewQueue};
use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::DomainEvent;
use support::flowing::Flowing;
use support::limited::{Limited, settings};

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
        .filter(|event| matches!(event, DomainEvent::JobUpdated { job } if *job == id));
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

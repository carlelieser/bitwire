//! An add whose jobs begin paused stores them paused in its own write, so
//! none starts however soon its queue has a slot (ARCHITECTURE §9.2).

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::{AddJob, Batch, NewJob};
use bw_core::api::add::{AddStart, OnDuplicate};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;

fn new_job(url: &str) -> NewJob {
    NewJob::from(AddJob {
        input: Locator::parse(url).expect("a URL"),
        directory: None,
        queue: None,
    })
}

const PAUSED: State = State::Paused {
    reason: PauseReason::User,
    resume_step: None,
};

fn batch(start: AddStart) -> Batch {
    Batch {
        on_duplicate: OnDuplicate::Add,
        start,
    }
}

#[tokio::test(start_paused = true)]
async fn no_job_of_a_paused_add_starts_while_its_queue_starts_the_others_at_once() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let links = [
        "https://example.com/a.bin",
        "https://example.com/b.bin",
        "https://example.com/c.bin",
    ];

    let paused = fixture
        .engine
        .add_batch(links.map(new_job).to_vec(), batch(AddStart::Paused))
        .await
        .expect("added");
    let control = fixture.engine.add(new_job(URL)).await.expect("added");
    fixture.wait_for_state(control.id, State::Complete).await;

    assert!(paused.jobs.iter().all(|job| job.state == PAUSED));
    for job in &paused.jobs {
        let stored = fixture.engine.job(job.id).await.expect("the job");
        assert_eq!(stored.state, PAUSED);
        assert_eq!(stored.started_at, None);
        let reason = PauseReason::User;
        assert_eq!(
            fixture.logged(job.id).await,
            [LogEvent::Added, LogEvent::Paused { reason }]
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_added_paused_downloads_once_resumed() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let added = fixture
        .engine
        .add_batch(vec![new_job(URL)], batch(AddStart::Paused))
        .await
        .expect("added");
    let id = added.jobs[0].id;

    fixture.engine.resume(id).await.expect("resumed");

    fixture.wait_for_state(id, State::Complete).await;
}

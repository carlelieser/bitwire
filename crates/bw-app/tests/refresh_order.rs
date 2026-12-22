//! `job.refreshSource` refuses a job in the wrong state before it reads
//! the job's request context (ARCHITECTURE §9.2), so neither its secrets'
//! origin nor the keychain decides the refusal.

mod support;

use bw_app::{AddJob, AppError, NewJob};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::StatePort;
use bw_core::request::{RequestContext, Secret};
use support::{Fixture, GatedProtocol, Setup, URL};

const SAME_SITE: &str = "https://example.com/files/renewed.bin";
const OTHER_SITE: &str = "https://mirror.example.net/file.bin";

/// A started fixture whose default queue is paused, so jobs stay queued.
async fn held_queue(setup: Setup) -> Fixture {
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    fixture
}

/// Adds a job on `URL` holding cookies; it stays queued.
async fn queued_with_secrets(fixture: &Fixture) -> JobId {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let new = NewJob {
        context: RequestContext {
            cookies: Some(Secret::new("session=s3cret")),
            ..RequestContext::default()
        },
        ..job.into()
    };
    fixture.engine.add(new).await.expect("add").id
}

fn is_wrong_state<T: std::fmt::Debug>(outcome: &Result<T, AppError>) -> bool {
    matches!(
        outcome,
        Err(AppError::NotAllowed {
            state: State::Queued,
            ..
        })
    )
}

#[tokio::test(start_paused = true)]
async fn a_queued_job_with_secrets_is_refused_for_its_state_on_another_site() {
    let fixture = held_queue(Setup::default()).await;
    let id = queued_with_secrets(&fixture).await;

    let other = Locator::parse(OTHER_SITE).expect("URL");
    let refused = fixture.engine.refresh_source(id, other).await;

    assert!(is_wrong_state(&refused), "{refused:?}");
}

#[tokio::test(start_paused = true)]
async fn a_queued_job_is_refused_for_its_state_without_the_keychain() {
    let fixture = held_queue(Setup::default()).await;
    let id = queued_with_secrets(&fixture).await;
    let before = fixture.state.request_context(id).await.expect("read");
    fixture.engine.stop().await;
    let locked = Setup {
        state: fixture.state.clone(),
        ..Setup::default()
    };
    locked.credentials.set_unavailable(true);
    let restarted = Fixture::start_with(locked, GatedProtocol::held()).await;

    let same = Locator::parse(SAME_SITE).expect("URL");
    let refused = restarted.engine.refresh_source(id, same).await;

    assert!(is_wrong_state(&refused), "{refused:?}");
    let after = restarted.state.request_context(id).await.expect("read");
    assert_eq!(after, before);
}

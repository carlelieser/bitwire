//! A changed request context is sealed under the job's next revision, which
//! is stored with the job, so a row from before the change never opens
//! again; and `job.update` finds or makes its key as `job.add` does, never
//! under the name of one that other rows need.

use crate::support::{Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, JobChange, NewJob, RequestChange};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, SealedContext, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};

const OTHER: &str = "https://example.com/files/other.bin";

fn with_cookies(url: &str, cookies: &str) -> NewJob {
    let job = AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new(cookies)),
            ..RequestContext::default()
        },
        ..job.into()
    }
}

fn cookies(value: Option<&str>) -> RequestChange {
    RequestChange {
        cookies: Some(value.map(Secret::new)),
        ..RequestChange::default()
    }
}

async fn update(fixture: &Fixture, id: JobId, request: RequestChange) -> Result<(), AppError> {
    let change = JobChange {
        request,
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.map(|_| ())
}

async fn stored(fixture: &Fixture, id: JobId) -> Option<SealedContext> {
    fixture.state.request_context(id).await.expect("read")
}

async fn put_back(fixture: &Fixture, id: JobId, sealed: SealedContext) {
    let write = StateWrite::PutRequestContext { job: id, sealed };
    fixture.state.commit(vec![write]).await.expect("commit");
}

fn unreadable(outcome: Result<RequestContext, AppError>) -> bool {
    matches!(outcome, Err(AppError::Credentials(failure))
        if failure.detail == Some(FailureDetail::CredentialsUnreadable))
}

/// A started fixture whose default queue is paused, so jobs stay queued.
async fn held_queue(setup: Setup) -> Fixture {
    let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    fixture
}

/// The same state and keychain under a new engine, which has not read the
/// key yet; its default queue is paused.
async fn restarted(fixture: Fixture) -> Fixture {
    fixture.engine.stop().await;
    let setup = Setup {
        state: fixture.state.clone(),
        credentials: fixture.credentials.clone(),
        ..Setup::default()
    };
    held_queue(setup).await
}

async fn resume(fixture: &Fixture) {
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
}

#[tokio::test(start_paused = true)]
async fn a_row_from_before_an_update_does_not_open() {
    let fixture = held_queue(Setup::default()).await;
    let id = fixture
        .engine
        .add(with_cookies(URL, "s=0"))
        .await
        .expect("add")
        .id;
    let added = stored(&fixture, id).await.expect("sealed");
    update(&fixture, id, cookies(Some("s=1"))).await.expect("update");
    let first = stored(&fixture, id).await.expect("sealed");
    update(&fixture, id, cookies(Some("s=2"))).await.expect("update");
    let second = stored(&fixture, id).await.expect("sealed");
    assert_eq!(fixture.engine.job(id).await.expect("job").context_revision, 2);

    for older in [added, first] {
        put_back(&fixture, id, older).await;
        assert!(unreadable(fixture.engine.request_context(id).await));
    }
    resume(&fixture).await;
    let failed = fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert!(matches!(failed.state, State::Failed(failure) if failure.kind == JobErrorKind::Storage));
    assert_eq!(
        failed.failure_detail(),
        Some(FailureDetail::CredentialsUnreadable)
    );
    assert_eq!(fixture.protocol.opens(), Vec::new(), "nothing was fetched");

    put_back(&fixture, id, second).await;
    let current = fixture.engine.request_context(id).await.expect("opens");
    assert_eq!(current.cookies, Some(Secret::new("s=2")));
}

#[tokio::test(start_paused = true)]
async fn the_attempt_after_an_update_opens_the_new_revision() {
    let fixture = held_queue(Setup::default()).await;
    let id = fixture
        .engine
        .add(with_cookies(URL, "s=0"))
        .await
        .expect("add")
        .id;
    update(&fixture, id, cookies(Some("s=1"))).await.expect("update");

    let fixture = restarted(fixture).await;
    resume(&fixture).await;

    let running = fixture
        .wait_for(id, |job| matches!(job.state, State::Active | State::Failed(_)))
        .await;
    assert_eq!(running.state, State::Active, "{:?}", running.failure_detail());
    assert_eq!(running.context_revision, 1, "read back after the restart");
}

#[tokio::test(start_paused = true)]
async fn clearing_the_only_context_lets_a_later_change_make_a_key() {
    let fixture = held_queue(Setup::default()).await;
    let id = fixture
        .engine
        .add(with_cookies(URL, "s=0"))
        .await
        .expect("add")
        .id;
    update(&fixture, id, cookies(None)).await.expect("clear");
    assert_eq!(stored(&fixture, id).await, None);
    fixture.credentials.clear();

    let fixture = restarted(fixture).await;
    update(&fixture, id, cookies(Some("s=1")))
        .await
        .expect("set again");

    assert_eq!(fixture.credentials.names().len(), 1, "a key was made");
    let context = fixture.engine.request_context(id).await.expect("opens");
    assert_eq!(context.cookies, Some(Secret::new("s=1")));
}

#[tokio::test(start_paused = true)]
async fn a_change_after_a_lost_key_seals_under_a_new_one_and_never_its_name() {
    let fixture = held_queue(Setup::default()).await;
    let id = fixture
        .engine
        .add(with_cookies(URL, "s=0"))
        .await
        .expect("add")
        .id;
    let other = fixture
        .engine
        .add(with_cookies(OTHER, "t=0"))
        .await
        .expect("add")
        .id;
    update(&fixture, id, cookies(None)).await.expect("clear");
    let lost = fixture.credentials.names();
    fixture.credentials.clear();

    let fixture = restarted(fixture).await;
    update(&fixture, id, cookies(Some("s=1"))).await.expect("update");

    let made = fixture.credentials.names();
    assert_eq!(made.len(), 1, "one key was made");
    assert!(!lost.contains(&made[0]), "the lost key's name was taken again");
    assert!(unreadable(fixture.engine.request_context(other).await));
    let context = fixture.engine.request_context(id).await.expect("opens");
    assert_eq!(context.cookies, Some(Secret::new("s=1")));
    assert_eq!(fixture.engine.job(id).await.expect("job").context_revision, 2);
}

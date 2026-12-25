//! Every keychain call has 10 s to answer (ARCHITECTURE §5, #554). A key
//! whose create did not answer is never named by `contexts.key_id`; its id
//! waits in `contexts.key_pending` until a delete of exactly that entry
//! succeeds, at the next start or before the next create, and an id the
//! row names is never deleted.

use std::sync::Arc;
use std::time::Duration;

use crate::support::{Fixture, GatedProtocol, Setup, URL, within};
use bw_app::{AddJob, AppError, NewJob};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use bw_testkit::fakes::{MemoryCredentials, MemoryState};

const DEADLINE: Duration = Duration::from_secs(10);
const KEY_ID: &str = "contexts.key_id";
const PENDING: &str = "contexts.key_pending";
const KEY_NAME: &str = "request-context-key-";
const EARLIER: &str = "0123456789abcdef0123456789abcdef";

fn with_cookies() -> NewJob {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new("session=abc")),
            ..RequestContext::default()
        },
        ..job.into()
    }
}

fn key_name(id: &str) -> String {
    format!("{KEY_NAME}{id}")
}

async fn setting(state: &MemoryState, key: &str) -> Option<String> {
    state.setting(key).await.expect("read")
}

async fn put_settings(state: &MemoryState, settings: &[(&str, &str)]) {
    let writes = settings.iter().map(|(key, value)| StateWrite::PutSetting {
        key: (*key).to_owned(),
        value: (*value).to_owned(),
    });
    state.commit(writes.collect()).await.expect("commit");
}

async fn started_on(state: Arc<MemoryState>, credentials: Arc<MemoryCredentials>) -> Fixture {
    let setup = Setup {
        state,
        credentials,
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::held()).await
}

async fn restarted(fixture: Fixture) -> Fixture {
    fixture.engine.stop().await;
    started_on(fixture.state.clone(), fixture.credentials.clone()).await
}

fn assert_unavailable(refused: Result<impl std::fmt::Debug, AppError>) {
    let Err(AppError::Credentials(failure)) = refused else {
        panic!("not refused for the keychain: {refused:?}");
    };
    assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnavailable));
}

/// An engine whose add timed out on a create, with the key that create
/// was to store landed late in the keychain, as a hung keychain's call
/// that finishes after the deadline stores it; and that key's id.
async fn timed_out() -> (Fixture, String) {
    let fixture = started_on(Arc::default(), Arc::default()).await;
    fixture.credentials.set_creates_held(true);
    let started = tokio::time::Instant::now();

    let refused = within(fixture.engine.add(with_cookies())).await;

    let refused = refused.expect("the add waits for ever on the keychain");
    assert_eq!(started.elapsed(), DEADLINE);
    assert_unavailable(refused);
    let pending = setting(&fixture.state, PENDING).await.expect("the pending id");
    fixture.credentials.put(&key_name(&pending), "late");
    fixture.credentials.set_creates_held(false);
    (fixture, pending)
}

#[tokio::test(start_paused = true)]
async fn a_create_the_keychain_does_not_answer_fails_the_add_at_10_s_and_names_no_key() {
    let (fixture, _) = timed_out().await;

    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    assert_eq!(setting(&fixture.state, KEY_ID).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_fetch_the_keychain_does_not_answer_fails_the_attempt_and_sends_nothing() {
    let fixture = started_on(Arc::default(), Arc::default()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    let id = fixture.engine.add(with_cookies()).await.expect("add").id;
    let fixture = restarted(fixture).await;
    fixture.credentials.set_held(true);

    fixture.engine.resume_queue(queue).await.expect("resume");

    let failed = fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert_eq!(
        failed.failure_detail(),
        Some(FailureDetail::CredentialsUnavailable)
    );
    assert_eq!(fixture.protocol.opens(), Vec::new(), "something was fetched");
}

#[tokio::test(start_paused = true)]
async fn the_next_start_deletes_the_key_a_timed_out_create_left_and_clears_its_mark() {
    let (fixture, _) = timed_out().await;

    let fixture = restarted(fixture).await;

    assert_eq!(fixture.credentials.names(), Vec::<String>::new());
    assert_eq!(setting(&fixture.state, PENDING).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_pending_key_the_row_names_is_never_deleted_and_its_mark_is_cleared() {
    let (state, credentials) = (
        Arc::new(MemoryState::default()),
        Arc::new(MemoryCredentials::default()),
    );
    put_settings(&state, &[(KEY_ID, EARLIER), (PENDING, EARLIER)]).await;
    credentials.put(&key_name(EARLIER), "the live key");
    credentials.set_deletes_refused(true);

    let fixture = started_on(state, credentials).await;

    assert_eq!(fixture.credentials.names(), vec![key_name(EARLIER)]);
    assert_eq!(setting(&fixture.state, PENDING).await, None);
    assert_eq!(setting(&fixture.state, KEY_ID).await.as_deref(), Some(EARLIER));
}

#[tokio::test(start_paused = true)]
async fn a_delete_that_fails_at_start_keeps_the_mark_and_the_start_goes_on() {
    let (state, credentials) = (
        Arc::new(MemoryState::default()),
        Arc::new(MemoryCredentials::default()),
    );
    put_settings(&state, &[(PENDING, EARLIER)]).await;
    credentials.put(&key_name(EARLIER), "an orphan");
    credentials.set_deletes_refused(true);

    let fixture = started_on(state, credentials).await;

    assert_eq!(fixture.credentials.names(), vec![key_name(EARLIER)]);
    assert_eq!(setting(&fixture.state, PENDING).await.as_deref(), Some(EARLIER));
    assert_eq!(fixture.engine.login_warnings(), Vec::new());
}

#[tokio::test(start_paused = true)]
async fn a_later_create_in_the_run_first_deletes_the_key_the_timed_out_one_left() {
    let (fixture, pending) = timed_out().await;

    fixture.engine.add(with_cookies()).await.expect("add");

    let key_id = setting(&fixture.state, KEY_ID).await.expect("the key's id");
    assert_ne!(key_id, pending);
    assert_eq!(fixture.credentials.names(), vec![key_name(&key_id)]);
    assert_eq!(setting(&fixture.state, PENDING).await, None);
}

#[tokio::test(start_paused = true)]
async fn no_create_follows_a_timed_out_one_until_its_key_is_deleted() {
    let (fixture, pending) = timed_out().await;
    fixture.credentials.set_deletes_refused(true);

    let refused = fixture.engine.add(with_cookies()).await;

    assert_unavailable(refused);
    assert_eq!(fixture.credentials.names(), vec![key_name(&pending)]);
    assert_eq!(setting(&fixture.state, PENDING).await, Some(pending));
    assert_eq!(setting(&fixture.state, KEY_ID).await, None);
}

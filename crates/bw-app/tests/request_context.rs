//! A job's request context through the engine: stored sealed only when it
//! has something in it, refused before anything is stored, never added
//! without the keychain, brought back by Undo with its job, and sealed
//! under its data folder's own key, which is never made again once lost.

mod support;

use std::sync::Arc;

use bw_app::{AddJob, AppError, Data, NewJob};
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::log::LogEvent;
use bw_core::ports::{FailureDetail, JobRecord, StatePort};
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::RequestField;
use bw_testkit::fakes::MemoryCredentials;
use support::{Fixture, GatedProtocol, Setup, URL};

const KEY_NAME: &str = "request-context-key-";

fn job() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    }
}

fn with_cookies(cookies: &str) -> NewJob {
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new(cookies)),
            ..RequestContext::default()
        },
        ..job().into()
    }
}

async fn stored(fixture: &Fixture, id: JobId) -> Option<bw_core::ports::SealedContext> {
    fixture.state.request_context(id).await.expect("read")
}

#[tokio::test(start_paused = true)]
async fn only_a_job_with_a_context_stores_one_and_needs_the_key() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    let plain = fixture.engine.add(job()).await.expect("add").id;
    assert_eq!(stored(&fixture, plain).await, None);
    assert_eq!(
        fixture.credentials.names(),
        Vec::<String>::new(),
        "no key was made for it"
    );

    let private = fixture
        .engine
        .add(with_cookies("session=abc"))
        .await
        .expect("add")
        .id;
    let sealed = stored(&fixture, private).await.expect("sealed");
    assert_eq!(sealed.nonce.len(), 24, "an XChaCha20 nonce");
    let names = fixture.credentials.names();
    assert_eq!(names.len(), 1, "the key was made: {names:?}");
    assert!(names[0].starts_with(KEY_NAME), "{names:?}");
}

#[tokio::test(start_paused = true)]
async fn without_the_keychain_a_job_with_a_context_is_not_added() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    fixture.credentials.set_unavailable(true);

    let refused = fixture.engine.add(with_cookies("session=hunter2")).await;

    let Err(AppError::Credentials(failure)) = refused else {
        panic!("added without the keychain: {refused:?}");
    };
    assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnavailable));
    assert!(!failure.message.contains("hunter2"), "{failure}");
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    fixture
        .engine
        .add(job())
        .await
        .expect("a job without a context needs no keychain");
}

#[tokio::test(start_paused = true)]
async fn a_refused_option_adds_nothing_and_makes_no_key() {
    let fixture = Fixture::start(GatedProtocol::held()).await;

    let refused = fixture.engine.add(with_cookies("session=hunter2\r\n")).await;

    let Err(AppError::RequestOption(refusal)) = refused else {
        panic!("added: {refused:?}");
    };
    assert_eq!(refusal.field, RequestField::Cookies);
    assert!(!refusal.reason.contains("hunter2"), "{}", refusal.reason);
    assert_eq!(fixture.engine.jobs().await.expect("jobs"), Vec::new());
    assert_eq!(fixture.credentials.names(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn undo_brings_the_context_back_with_its_job() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = fixture
        .engine
        .add(with_cookies("session=abc"))
        .await
        .expect("add")
        .id;
    fixture.wait_for_state(id, State::Active).await;
    let before = stored(&fixture, id).await.expect("sealed");

    let removed = fixture.engine.remove(id, Data::Keep).await.expect("remove");
    assert_eq!(stored(&fixture, id).await, None, "the context left with its job");
    let removal = fixture
        .engine
        .keep_for_undo(removed.into_iter().collect())
        .expect("kept for undo");
    fixture.engine.restore(removal).await.expect("restore");

    assert_eq!(stored(&fixture, id).await, Some(before));
}

/// An engine on `fixture`'s state and keychain, as after a restart: it has
/// not read the key yet.
async fn restarted(fixture: Fixture) -> Fixture {
    fixture.engine.stop().await;
    let setup = Setup {
        state: fixture.state.clone(),
        credentials: fixture.credentials.clone(),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::held()).await
}

/// Adds a job with a context to the default queue, paused first.
async fn paused_add(fixture: &Fixture) -> JobId {
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    fixture
        .engine
        .add(with_cookies("session=abc"))
        .await
        .expect("add")
        .id
}

/// Adds a job with a context to a paused queue, then restarts the engine.
async fn waiting_after_restart() -> (Fixture, JobId) {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let id = paused_add(&fixture).await;
    (restarted(fixture).await, id)
}

fn failed_with(job: &JobRecord, detail: FailureDetail) -> bool {
    let kind = JobErrorKind::Storage;
    let is_failed = matches!(job.state, State::Failed(Failure { kind: failed, .. }) if failed == kind);
    is_failed && job.error_detail == Some(detail)
}

#[tokio::test(start_paused = true)]
async fn a_locked_keychain_fails_the_attempt_until_a_retry_after_unlocking() {
    let (fixture, id) = waiting_after_restart().await;
    fixture.credentials.set_unavailable(true);

    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
    let failed = fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert!(
        failed_with(&failed, FailureDetail::CredentialsUnavailable),
        "{failed:?}"
    );
    assert_eq!(fixture.protocol.opens(), Vec::new(), "nothing was fetched");
    let log = fixture.state.job_log(id, None).await.expect("log").entries;
    let last = log.last().map(|logged| &logged.entry.event);
    assert!(
        matches!(
            last,
            Some(LogEvent::Failed {
                detail: Some(FailureDetail::CredentialsUnavailable),
                ..
            })
        ),
        "{last:?}"
    );

    fixture.credentials.set_unavailable(false);
    fixture.engine.retry(id, false).await.expect("retry");
    let running = fixture.wait_for_state(id, State::Active).await;
    assert_eq!(running.error_detail, None);
}

#[tokio::test(start_paused = true)]
async fn each_data_folder_keeps_its_own_key_in_a_shared_keychain() {
    let credentials = Arc::new(MemoryCredentials::default());
    let mut jobs = Vec::new();
    for _ in 0..2 {
        let setup = Setup {
            credentials: credentials.clone(),
            ..Setup::default()
        };
        let fixture = Fixture::start_with(setup, GatedProtocol::held()).await;
        let id = paused_add(&fixture).await;
        jobs.push((restarted(fixture).await, id));
    }

    assert_eq!(credentials.names().len(), 2, "{:?}", credentials.names());
    for (fixture, id) in jobs {
        let queue = fixture.engine.default_queue();
        fixture.engine.resume_queue(queue).await.expect("resume");
        fixture.wait_for_state(id, State::Active).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_lost_key_is_never_made_again_while_saved_contexts_need_it() {
    let (fixture, id) = waiting_after_restart().await;
    fixture.credentials.clear();

    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
    let failed = fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;
    assert!(
        failed_with(&failed, FailureDetail::CredentialsUnreadable),
        "{failed:?}"
    );
    assert_eq!(
        fixture.credentials.names(),
        Vec::<String>::new(),
        "opening made no key"
    );

    let refused = fixture.engine.add(with_cookies("session=abc")).await;
    let Err(AppError::Credentials(failure)) = refused else {
        panic!("sealed under a new key: {refused:?}");
    };
    assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnreadable));
    assert_eq!(
        fixture.credentials.names(),
        Vec::<String>::new(),
        "sealing made no key"
    );
    assert_eq!(fixture.engine.jobs().await.expect("jobs").len(), 1);
}

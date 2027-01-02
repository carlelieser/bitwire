use crate::support;

use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::{AddJob, AppError, JobChange, NewJob, RequestChange};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, SealedContext, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use bw_core::request_rules::RequestField;

const OTHER: &str = "https://example.com/files/other.bin";

fn with_context(url: &str, cookies: &str) -> NewJob {
    let job = AddJob {
        input: Locator::parse(url).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        context: RequestContext {
            cookies: Some(Secret::new(cookies)),
            headers: vec![("Authorization".to_owned(), Secret::new("Bearer first"))],
            user_agent: Some("Agent/1".to_owned()),
            ..RequestContext::default()
        },
        ..job.into()
    }
}

async fn stored(fixture: &Fixture, id: JobId) -> Option<SealedContext> {
    fixture.state.request_context(id).await.expect("read")
}

async fn update(fixture: &Fixture, id: JobId, request: RequestChange) -> Result<(), AppError> {
    let change = JobChange {
        request,
        ..JobChange::default()
    };
    fixture.engine.update_job(id, change).await.map(|_| ())
}

fn credential_detail<T: std::fmt::Debug>(outcome: &Result<T, AppError>) -> Option<FailureDetail> {
    match outcome {
        Err(AppError::Credentials(failure)) => failure.detail,
        other => panic!("not a credential refusal: {other:?}"),
    }
}

/// A started fixture whose default queue is paused, so jobs stay queued.
async fn held_queue() -> Fixture {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let queue = fixture.engine.default_queue();
    fixture.engine.pause_queue(queue).await.expect("pause");
    fixture
}

#[tokio::test(start_paused = true)]
async fn a_change_replaces_and_clears_options_under_a_fresh_nonce() {
    let fixture = held_queue().await;
    let id = fixture
        .engine
        .add(with_context(URL, "session=old"))
        .await
        .expect("add")
        .id;
    let before = stored(&fixture, id).await.expect("sealed");

    let replace = RequestChange {
        cookies: Some(Some(Secret::new("session=new"))),
        headers: Some(Vec::new()),
        ..RequestChange::default()
    };
    update(&fixture, id, replace).await.expect("update");

    let after = stored(&fixture, id).await.expect("still sealed");
    assert_ne!(after.nonce, before.nonce, "sealed under a fresh nonce");
    assert_ne!(after.ciphertext, before.ciphertext, "the old ciphertext is gone");
    let context = fixture.engine.request_context(id).await.expect("opens");
    assert_eq!(context.cookies, Some(Secret::new("session=new")));
    assert_eq!(context.headers, Vec::new(), "an empty list removes the headers");
    assert_eq!(context.user_agent.as_deref(), Some("Agent/1"), "kept");

    let clear = RequestChange {
        cookies: Some(None),
        user_agent: Some(None),
        ..RequestChange::default()
    };
    update(&fixture, id, clear).await.expect("update");

    assert_eq!(stored(&fixture, id).await, None, "nothing left, so no row");
    let context = fixture.engine.request_context(id).await.expect("empty");
    assert_eq!(context, RequestContext::default());
}

#[tokio::test(start_paused = true)]
async fn a_refused_change_changes_nothing_and_quotes_no_value() {
    let fixture = held_queue().await;
    let id = fixture
        .engine
        .add(with_context(URL, "session=old"))
        .await
        .expect("add")
        .id;
    let before = stored(&fixture, id).await.expect("sealed");
    let change = JobChange {
        name: Some("renamed.bin".to_owned()),
        request: RequestChange {
            cookies: Some(Some(Secret::new("session=hunter2\r\n"))),
            ..RequestChange::default()
        },
        ..JobChange::default()
    };

    let refused = fixture.engine.update_job(id, change).await;

    let Err(AppError::RequestOption(refusal)) = refused else {
        panic!("changed: {refused:?}");
    };
    assert_eq!(refusal.field, RequestField::Cookies);
    assert!(!refusal.reason.contains("hunter2"), "{}", refusal.reason);
    assert_eq!(stored(&fixture, id).await, Some(before));
    let job = fixture.engine.job(id).await.expect("job");
    assert_ne!(job.source.name, "renamed.bin", "no other field changed either");
}

#[tokio::test(start_paused = true)]
async fn a_sealed_row_opens_only_under_its_own_job() {
    let fixture = held_queue().await;
    let first = fixture
        .engine
        .add(with_context(URL, "session=first"))
        .await
        .expect("add")
        .id;
    let second = fixture
        .engine
        .add(with_context(OTHER, "session=second"))
        .await
        .expect("add")
        .id;
    let moved = stored(&fixture, first).await.expect("sealed");

    let swap = StateWrite::PutRequestContext {
        job: second,
        sealed: moved,
    };
    fixture.state.commit(vec![swap]).await.expect("commit");

    let read = fixture.engine.request_context(second).await;
    assert_eq!(
        credential_detail(&read),
        Some(FailureDetail::CredentialsUnreadable)
    );
    let queue = fixture.engine.default_queue();
    fixture.engine.resume_queue(queue).await.expect("resume");
    let failed = fixture
        .wait_for(second, |job| matches!(job.status.state, State::Failed(_)))
        .await;
    let State::Failed(failure) = failed.status.state else {
        unreachable!("waited for a failure");
    };
    assert_eq!(failure.kind, JobErrorKind::Storage);
    assert_eq!(
        failed.failure_detail(),
        Some(FailureDetail::CredentialsUnreadable)
    );
    let opened = fixture.engine.request_context(first).await.expect("opens");
    assert_eq!(opened.cookies, Some(Secret::new("session=first")));
}

#[tokio::test(start_paused = true)]
async fn a_secret_change_replaces_an_unreadable_row() {
    let fixture = held_queue().await;
    let first = fixture
        .engine
        .add(with_context(URL, "session=first"))
        .await
        .expect("add")
        .id;
    let second = fixture
        .engine
        .add(with_context(OTHER, "session=second"))
        .await
        .expect("add")
        .id;
    let moved = stored(&fixture, first).await.expect("sealed");
    fixture
        .state
        .commit(vec![StateWrite::PutRequestContext {
            job: second,
            sealed: moved,
        }])
        .await
        .expect("commit");

    let refused = update(
        &fixture,
        second,
        RequestChange {
            user_agent: Some(Some("Agent/2".to_owned())),
            ..RequestChange::default()
        },
    )
    .await;
    assert_eq!(
        credential_detail(&refused),
        Some(FailureDetail::CredentialsUnreadable)
    );

    let replaced = RequestChange {
        cookies: Some(Some(Secret::new("session=new"))),
        ..RequestChange::default()
    };
    update(&fixture, second, replaced).await.expect("update");
    assert_eq!(
        fixture.engine.request_context(second).await.expect("opens").cookies,
        Some(Secret::new("session=new"))
    );
}

#[tokio::test(start_paused = true)]
async fn a_change_without_the_keychain_changes_nothing() {
    let fixture = held_queue().await;
    let id = fixture
        .engine
        .add(with_context(URL, "session=old"))
        .await
        .expect("add")
        .id;
    let before = stored(&fixture, id).await.expect("sealed");
    fixture.engine.stop().await;
    let locked = support::Setup {
        state: fixture.state.clone(),
        ..support::Setup::default()
    };
    locked.credentials.set_unavailable(true);
    let restarted = Fixture::start_with(locked, GatedProtocol::held()).await;

    let change = RequestChange {
        user_agent: Some(Some("Agent/2".to_owned())),
        ..RequestChange::default()
    };
    let refused = update(&restarted, id, change).await;

    assert_eq!(
        credential_detail(&refused),
        Some(FailureDetail::CredentialsUnavailable)
    );
    assert_eq!(stored(&restarted, id).await, Some(before));
    assert_eq!(restarted.engine.job(id).await.expect("job").status.state, State::Queued);
}

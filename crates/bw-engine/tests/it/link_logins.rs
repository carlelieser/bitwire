//! The clock moves only where a test moves it; each server sees one job's
//! requests one after another, as a single connection sends them.

mod at_start;
mod backed;
mod fixture;
mod held_reader;
mod scrub_at_exit;
mod scrub_owed;
mod scrub_replaced;
mod scrub_soon;

use std::sync::Arc;

use bw_core::job::State;
use bw_core::ports::{FailureDetail, StatePort};
use bw_testkit::fakes::MemoryCredentials;
use bw_testkit::server::FaultServer;

use self::fixture::{
    JOB, Opened, PATH, assert_hidden, assert_not_stored, assert_sealed_at_rest, protected, stored_before,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_link_login_moves_into_the_credentials_once_at_open() {
    let (server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    stored_before(&data.path().join("bitwire.db"), &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());

    let opened = Opened::start(data.path(), folder.path(), &credentials).await;

    let moved = opened.engine.job(JOB).await.expect("job");
    assert!(!moved.source.input.has_login(), "moved before the start returns");
    assert!(server.requests().is_empty(), "moved at open, with no attempt");
    assert_not_stored(data.path());
    assert_eq!(opened.mark().await, None, "no scrub is owed");
    assert_eq!(opened.engine.login_warnings(), Vec::new());
    opened.engine.resume(JOB).await.expect("resume");
    assert_eq!(opened.ended().await, State::Complete);
    let job = opened.engine.job(JOB).await.expect("job");
    assert_eq!(job.source.input.to_string(), server.url(PATH).as_str());
    assert!(!job.source.input.has_login(), "the stored link holds no login");
    assert_eq!(job.source.context_revision, 1);
    assert_hidden("the engine", &opened.reported().await);
    opened.engine.stop().await;
    let again = Opened::start(data.path(), folder.path(), &credentials).await;
    let kept = again.store.job(JOB).await.expect("read").expect("stored");
    assert_eq!(kept.source.context_revision, 1, "a second open moves nothing");
    again.engine.stop().await;
    assert_not_stored(data.path());
}

/// NFR-S2: the credential written at open is not in the database or its
/// WAL in plain text.
#[tokio::test(flavor = "multi_thread")]
async fn a_written_credential_is_not_in_the_database_or_its_wal_in_plain_text() {
    let (_server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    stored_before(&data.path().join("bitwire.db"), &link, "paused:user");
    let credentials = Arc::new(MemoryCredentials::default());

    let opened = Opened::start(data.path(), folder.path(), &credentials).await;

    assert!(!credentials.names().is_empty(), "no credential was written");
    assert_sealed_at_rest(data.path());
    opened.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_waits_in_its_link_until_the_credential_store_answers() {
    let (server, link) = protected().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    stored_before(&data.path().join("bitwire.db"), &link, "queued");
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.set_unavailable(true);

    let opened = Opened::start(data.path(), folder.path(), &credentials).await;

    assert!(matches!(opened.ended().await, State::Failed(_)));
    let job = opened.engine.job(JOB).await.expect("job");
    assert_eq!(job.failure_detail(), Some(FailureDetail::CredentialsUnavailable));
    assert!(job.source.input.has_login(), "kept where it was");
    assert_hidden("the engine", &opened.reported().await);
    assert!(server.requests().is_empty(), "nothing is sent from the link");
    credentials.set_unavailable(false);
    opened.engine.retry(JOB, false).await.expect("retry");

    assert_eq!(opened.ended().await, State::Complete);
    let job = opened.engine.job(JOB).await.expect("job");
    assert!(!job.source.input.has_login());
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization")
            .is_some_and(|value| value.starts_with("Basic "))
    );
    opened.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_in_the_stored_link_keeps_a_refresh_on_its_origin() {
    let (server, link) = protected().await;
    let elsewhere = FaultServer::start().await;
    let (data, folder) = (
        tempfile::tempdir().expect("data"),
        tempfile::tempdir().expect("folder"),
    );
    stored_before(&data.path().join("bitwire.db"), &link, "queued");
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.set_unavailable(true);
    let opened = Opened::start(data.path(), folder.path(), &credentials).await;
    assert!(matches!(opened.ended().await, State::Failed(_)));

    let other = bw_core::locator::Locator::Url(elsewhere.url(PATH));
    let refused = opened.engine.refresh_source(JOB, other).await;

    let Err(bw_app::AppError::RequestOption(refusal)) = refused else {
        panic!("a new link on another site is taken: {refused:?}");
    };
    assert_eq!(refusal.field.name(), "credentials");
    assert!(opened.engine.job(JOB).await.expect("job").source.input.has_login());
    credentials.set_unavailable(false);
    let same = bw_core::locator::Locator::Url(server.url(PATH));
    opened
        .engine
        .refresh_source(JOB, same)
        .await
        .expect("the same site");
    assert_eq!(opened.ended().await, State::Complete);
    assert!(!opened.engine.job(JOB).await.expect("job").source.input.has_login());
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization").is_some(),
        "the login moved and signs in"
    );
    assert!(elsewhere.requests().is_empty(), "the other site is never asked");
    opened.engine.stop().await;
    assert_not_stored(data.path());
}

//! A job's credentials end to end, over the real HTTP adapter and a
//! database file: they sign in when the server asks, a link's user name
//! and password move into them and out of every record, nothing on disk
//! holds them in plain text, and a job whose sign-in was refused resumes
//! from its part once `job.update` gives new ones. The clock moves only
//! when a test moves it; each server sees one job's requests one after
//! another, as a single connection sends them.

use std::time::Duration;

use crate::support::sign_in::{
    HALF, NEW_PASSWORD, PASSWORD, PATH, Setup, USER, body, failed_with, holds, is_backoff, password,
    protected, stored_bytes,
};
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AuthScheme, FailureDetail, StatePort};
use bw_testkit::server::{Fault, Scheme, SignIn};

#[tokio::test(flavor = "multi_thread")]
async fn a_link_with_a_login_signs_in_and_keeps_it_out_of_every_record() {
    let server = protected(&[Scheme::DigestSha256, Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;
    let mut link = server.url(PATH);
    link.set_username(USER).expect("a user name");
    link.set_password(Some(PASSWORD)).expect("a password");

    let id = setup.add(Locator::Url(link), None).await;

    assert_eq!(setup.ended(id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, body());
    assert_eq!(
        setup.engine.job(id).await.expect("job").input,
        Locator::Url(server.url(PATH))
    );
    let reported = setup.reported(id).await;
    for secret in [USER, PASSWORD] {
        assert!(!reported.contains(secret), "{secret} is reported: {reported}");
    }
    setup.engine.stop().await;
    let stored = stored_bytes(setup.data.path());
    for secret in [USER, PASSWORD] {
        assert!(!holds(&stored, secret), "{secret} is stored in plain text");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_sign_in_fails_the_job_with_how_the_server_asked() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;

    let id = setup.add(Locator::Url(server.url(PATH)), None).await;

    assert_eq!(
        failed_with(setup.ended(id).await),
        Some(JobErrorKind::AuthRequired)
    );
    let job = setup.engine.job(id).await.expect("job");
    assert_eq!(job.failure_detail(), Some(FailureDetail::SignInNeeded));
    let challenge = job.failure_challenge().cloned().expect("the challenge");
    assert_eq!(challenge.origin, server.url("/").origin().ascii_serialization());
    assert_eq!(challenge.schemes, [AuthScheme::Basic]);
    assert_eq!(challenge.realm.as_deref(), Some("files@example.test"));
    setup.engine.stop().await;
    let reopened = setup.store.job(id).await.expect("read");
    assert_eq!(
        reopened.expect("stored").failure_challenge().cloned(),
        Some(challenge),
        "kept in the database"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_sign_in_resumes_from_its_part_with_new_credentials() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    server.inject(PATH, Fault::ChangeEtag("\"v1\"".to_owned()));
    server.inject(PATH, Fault::DropAfter(HALF));
    let setup = Setup::new().await;
    let id = setup
        .add(Locator::Url(server.url(PATH)), Some(password(PASSWORD)))
        .await;
    let paused = setup.reaches(id, |state| matches!(state, State::Waiting | State::Failed(_)));
    assert_eq!(paused.await, State::Waiting, "the drop waits to retry");
    setup.clock.sleeping(is_backoff).await;

    server.protect(PATH, SignIn::new(&[Scheme::Basic], USER, NEW_PASSWORD));
    setup.clock.advance(Duration::from_secs(3_600));

    assert_eq!(
        failed_with(setup.ended(id).await),
        Some(JobErrorKind::AuthRequired)
    );
    let job = setup.engine.job(id).await.expect("job");
    assert_eq!(job.failure_detail(), Some(FailureDetail::SignInRejected));
    let kept = job.completed_bytes;
    assert!(kept > 0, "the part is kept");
    setup.sign_in_again(id, NEW_PASSWORD).await;

    assert_eq!(setup.ended(id).await, State::Complete);
    let saved = std::fs::read(setup.folder.path().join("private.bin")).expect("downloaded file");
    assert_eq!(saved, body());
    let last = server.requests().pop().expect("a request");
    let range = last.range.expect("a range");
    assert!(
        range.starts_with(&format!("bytes={kept}-")),
        "resumed from the part: {range}"
    );
    setup.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_on_another_site_is_refused_while_the_job_has_credentials() {
    let server = protected(&[Scheme::Basic], PASSWORD).await;
    let elsewhere = protected(&[Scheme::Basic], PASSWORD).await;
    let setup = Setup::new().await;
    let id = setup
        .add(Locator::Url(server.url("/gone.bin")), Some(password(PASSWORD)))
        .await;
    assert!(matches!(setup.ended(id).await, State::Failed(_)));

    let refused = setup
        .engine
        .refresh_source(id, Locator::Url(elsewhere.url(PATH)))
        .await;

    let Err(bw_app::AppError::RequestOption(refusal)) = refused else {
        panic!("a new link on another site is taken: {refused:?}");
    };
    assert_eq!(refusal.field.name(), "credentials");
    assert!(elsewhere.requests().is_empty(), "the other site is never asked");
    setup
        .engine
        .refresh_source(id, Locator::Url(server.url(PATH)))
        .await
        .expect("the same site");
    assert_eq!(setup.ended(id).await, State::Complete);
    let sent = server.requests().pop().expect("a request");
    assert!(
        sent.header("authorization").is_some(),
        "the job's own site is signed in to"
    );
    assert!(elsewhere.requests().is_empty(), "the other site is never asked");
}

//! A `job.refreshSource` link and the job's saved secrets (ARCHITECTURE
//! §9.2), over the real HTTP adapter and a database file: a new link on
//! the same origin keeps them; one on another origin is refused while they
//! are saved, and once they are cleared it moves and the new origin gets
//! none of them. The first link is never served, so the job fails before
//! the refresh.

mod support;

use bw_app::{AppError, JobChange, RequestChange};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request_rules::RequestField;
use bw_testkit::server::{FaultServer, Resource};
use support::stored::{
    AGENT, COOKIE, EXPIRED, FRESH, Stored, TOKEN, asked, carries_no_secret, carries_secrets, secrets,
};

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_on_the_same_origin_keeps_the_secrets() {
    let server = FaultServer::start().await;
    server.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let id = stored.failed_job(&server, secrets()).await;

    let fresh = Locator::Url(server.url(FRESH));
    stored.engine.refresh_source(id, fresh).await.expect("refreshed");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&server, FRESH);
    assert!(!fetched.is_empty());
    assert!(fetched.iter().all(carries_secrets), "{fetched:?}");
    stored.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_on_another_origin_is_refused_while_secrets_are_saved() {
    let (expired, elsewhere) = (FaultServer::start().await, FaultServer::start().await);
    elsewhere.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let id = stored.failed_job(&expired, secrets()).await;

    let fresh = Locator::Url(elsewhere.url(FRESH));
    let refused = stored.engine.refresh_source(id, fresh).await;

    let Err(AppError::RequestOption(refusal)) = refused else {
        panic!("not refused as an option: {refused:?}");
    };
    assert_eq!(
        (refusal.field, refusal.path.as_str()),
        (RequestField::Cookies, "cookies")
    );
    for secret in ["c00k1e-s3cret", "t0ken-s3cret"] {
        assert!(!refusal.reason.contains(secret), "{}", refusal.reason);
    }
    let job = stored.engine.job(id).await.expect("job");
    assert!(matches!(job.state, State::Failed(_)));
    assert_eq!(job.input, Locator::Url(expired.url(EXPIRED)));
    assert_eq!(elsewhere.requests(), Vec::new(), "nothing reached the other site");
    stored.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cleared_secrets_let_the_link_move_and_none_reach_the_new_origin() {
    let (expired, elsewhere) = (FaultServer::start().await, FaultServer::start().await);
    elsewhere.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let id = stored.failed_job(&expired, secrets()).await;
    let first = stored.ciphertext(id).await;
    let clear = RequestChange {
        cookies: Some(None),
        headers: Some(Vec::new()),
        ..RequestChange::default()
    };
    let change = JobChange {
        request: clear,
        ..JobChange::default()
    };
    stored.engine.update_job(id, change).await.expect("cleared");
    let cleared = stored.ciphertext(id).await;

    let fresh = Locator::Url(elsewhere.url(FRESH));
    stored.engine.refresh_source(id, fresh).await.expect("refreshed");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&elsewhere, FRESH);
    assert!(!fetched.is_empty());
    let is_plain = |request: &_| carries_no_secret(request) && request.header("user-agent") == Some(AGENT);
    assert!(fetched.iter().all(is_plain), "{fetched:?}");
    assert!(!stored.holds(&first), "the row with the secrets is still on disk");
    assert!(
        !stored.holds(&cleared),
        "the row bound to the old link is still on disk"
    );
    for plain in [COOKIE, TOKEN] {
        assert!(!stored.holds(plain.as_bytes()));
    }
    stored.engine.stop().await;
}

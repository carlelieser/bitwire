//! A row sealed before contexts kept their origin (ARCHITECTURE §5): its
//! secrets are bound to the job's link when the job's log shows the link
//! never changed, and sent nowhere when it moved, so a job refreshed onto
//! another site before this check never gives that site its old secrets.

mod support;

use bw_app::AppError;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::server::{FaultServer, Resource};
use support::stored::{EXPIRED, FRESH, Stored, asked, carries_no_secret, carries_secrets, user_agent};

/// Cookies and a header, as a Bitwire that kept no origin sealed them.
const OLDER_PLAIN: &[u8] =
    br#"{"cookies":"session=c00k1e-s3cret","headers":[["Authorization","Bearer t0ken-s3cret"]]}"#;

#[tokio::test(flavor = "multi_thread")]
async fn an_older_row_on_a_link_that_never_moved_is_bound_to_it() {
    let (server, elsewhere) = (FaultServer::start().await, FaultServer::start().await);
    let stored = Stored::start().await;
    let id = stored.failed_job(&server, user_agent()).await;
    stored.put_older_row(id, OLDER_PLAIN).await;
    server.serve(EXPIRED, Resource::new(&b"fresh"[..]));
    let before = asked(&server, EXPIRED).len();

    stored.engine.retry(id, false).await.expect("retried");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&server, EXPIRED).split_off(before);
    assert!(!fetched.is_empty());
    assert!(fetched.iter().all(carries_secrets), "{fetched:?}");
    let fresh = Locator::Url(elsewhere.url(FRESH));
    let refreshed = stored.engine.refresh_source(id, fresh).await;
    assert!(
        matches!(refreshed, Err(AppError::RequestOption(_))),
        "{refreshed:?}"
    );
    stored.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_row_on_a_link_that_moved_sends_nothing() {
    let (expired, elsewhere) = (FaultServer::start().await, FaultServer::start().await);
    let stored = Stored::start().await;
    let id = stored.failed_job(&expired, user_agent()).await;
    let moved = Locator::Url(elsewhere.url(FRESH));
    stored.engine.refresh_source(id, moved).await.expect("refreshed");
    assert!(matches!(stored.ended(id).await, State::Failed(_)));
    stored.put_older_row(id, OLDER_PLAIN).await;
    elsewhere.serve(FRESH, Resource::new(&b"fresh"[..]));
    let before = asked(&elsewhere, FRESH).len();

    stored.engine.retry(id, false).await.expect("retried");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&elsewhere, FRESH);
    assert!(fetched.len() > before, "the retry fetched: {fetched:?}");
    assert!(fetched.iter().all(carries_no_secret), "{fetched:?}");
    let context = stored.engine.request_context(id).await.expect("opens");
    assert_eq!((context.cookies, context.headers), (None, Vec::new()));
    stored.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_row_keeps_its_secrets_across_a_same_origin_refresh() {
    let server = FaultServer::start().await;
    server.serve(FRESH, Resource::new(&b"fresh"[..]));
    let stored = Stored::start().await;
    let id = stored.failed_job(&server, user_agent()).await;
    stored.put_older_row(id, OLDER_PLAIN).await;

    let fresh = Locator::Url(server.url(FRESH));
    stored.engine.refresh_source(id, fresh).await.expect("refreshed");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&server, FRESH);
    assert!(!fetched.is_empty());
    assert!(fetched.iter().all(carries_secrets), "{fetched:?}");
    stored.engine.stop().await;
}

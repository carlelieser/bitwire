//! A row bound to no origin must never send its secrets, even to the job's
//! own link.

use crate::support::stored::{AGENT, EXPIRED, Stored, asked, carries_no_secret, user_agent};
use bw_core::job::State;
use bw_testkit::server::{FaultServer, Resource};

const UNBOUND_PLAIN: &[u8] = br#"{"cookies":"session=c00k1e-s3cret","headers":[["Authorization","Bearer t0ken-s3cret"]],"userAgent":"Mozilla/5.0 (Bitwire test)"}"#;

#[tokio::test(flavor = "multi_thread")]
async fn an_unbound_row_sends_nothing_and_is_erased_when_an_attempt_opens_it() {
    let server = FaultServer::start().await;
    let stored = Stored::start().await;
    let id = stored.failed_job(&server, user_agent()).await;
    stored.put_unbound_row(id, UNBOUND_PLAIN).await;
    let unbound = stored.ciphertext(id).await;
    server.serve(EXPIRED, Resource::new(&b"fresh"[..]));
    let before = asked(&server, EXPIRED).len();

    stored.engine.retry(id, false).await.expect("retried");

    assert_eq!(stored.ended(id).await, State::Complete);
    let fetched = asked(&server, EXPIRED).split_off(before);
    assert!(!fetched.is_empty());
    let is_plain = |request: &_| carries_no_secret(request) && request.header("user-agent") == Some(AGENT);
    assert!(fetched.iter().all(is_plain), "{fetched:?}");
    assert!(!stored.holds(&unbound), "the unbound row is still on disk");
    let context = stored.engine.request_context(id).await.expect("opens");
    assert_eq!((context.cookies, context.headers), (None, Vec::new()));
    assert_eq!(context.user_agent.as_deref(), Some(AGENT));
    stored.engine.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unbound_row_is_erased_when_its_options_are_read() {
    let server = FaultServer::start().await;
    let stored = Stored::start().await;
    let id = stored.failed_job(&server, user_agent()).await;
    stored.put_unbound_row(id, UNBOUND_PLAIN).await;
    let unbound = stored.ciphertext(id).await;
    let revision = stored.engine.job(id).await.expect("job").source.context_revision;

    let context = stored.engine.request_context(id).await.expect("opens");

    assert_eq!((context.cookies, context.headers), (None, Vec::new()));
    assert!(!stored.holds(&unbound), "the unbound row is still on disk");
    let job = stored.engine.job(id).await.expect("job");
    assert_eq!(job.source.context_revision, revision + 1);
    let reopened = stored.engine.request_context(id).await.expect("opens");
    assert_eq!(reopened.user_agent.as_deref(), Some(AGENT));
    stored.engine.stop().await;
}

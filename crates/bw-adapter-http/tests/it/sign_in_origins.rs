//! Where a job's credentials go (ARCHITECTURE §12.3): only to the origin
//! of its own input, so never after a redirect to another origin nor to
//! `http` from `https`, and over `http` only when the person allowed it.
//! Each test's requests run one after another on one task, so each
//! server sees them in the order they are sent.

use crate::support;

use bw_core::ports::{FailureDetail, ProtocolPort};
use bw_core::request::RequestContext;
use bw_testkit::server::{FaultServer, Redirect, Scheme, SignIn};

use crate::support::{BODY, PATH, Signed, authorizations, password, serving};

fn ann() -> SignIn {
    SignIn::new(&[Scheme::Basic], "ann", "right")
}

#[tokio::test]
async fn a_redirect_to_another_origin_carries_no_credentials() {
    let origin = FaultServer::start().await;
    let elsewhere = serving(FaultServer::start().await).await;
    origin.protect("/go", ann());
    origin.redirect("/go", Redirect::new(302, elsewhere.url(PATH).as_str()));
    elsewhere.protect(PATH, ann());
    let start = origin.url("/go");
    let signed = Signed::starting_at(origin, start, Vec::new());

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNotSent));
    let asking = failure.challenge.expect("the challenge").origin;
    assert_eq!(asking, elsewhere.url("/").origin().ascii_serialization());
    assert!(signed.authorizations()[1].is_some(), "the origin is signed in to");
    assert_eq!(authorizations(&elsewhere), [None]);
}

#[tokio::test]
async fn a_redirect_from_https_to_http_carries_no_credentials() {
    let secure = FaultServer::start_tls().await;
    let plain = serving(FaultServer::start().await).await;
    secure.protect("/go", ann());
    secure.redirect("/go", Redirect::new(302, plain.url(PATH).as_str()));
    plain.protect(PATH, ann());
    let roots = secure.root_certificate().into_iter().collect();
    let start = secure.url("/go");
    let signed = Signed::starting_at(secure, start, roots);

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNotSent));
    assert_eq!(authorizations(&plain), [None]);
}

#[tokio::test]
async fn a_redirect_within_the_origin_keeps_its_sign_in() {
    let signed = support::plain().await;
    signed.server.redirect("/go", Redirect::new(302, PATH));
    signed.server.protect(PATH, ann());
    let start = signed.server.url("/go");
    let signed = Signed::starting_at(signed.server, start, Vec::new());

    let body = signed
        .download(&password("ann", "right"))
        .await
        .expect("the download signs in");

    assert_eq!(body, BODY);
}

#[tokio::test]
async fn credentials_go_over_http_only_when_allowed() {
    let signed = support::plain().await;
    signed.server.protect(PATH, ann());
    let mut context = password("ann", "right");
    let credentials = context.credentials.as_mut().expect("credentials");
    credentials.can_send_unencrypted = false;

    let failure = signed.probe_failure(&context).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNotSent));
    assert_eq!(signed.authorizations(), [None]);
    let allowed: RequestContext = password("ann", "right");
    signed.probe(&allowed).await;
}

#[tokio::test]
async fn an_http_link_moved_to_https_on_another_port_carries_no_credentials() {
    let plain = FaultServer::start().await;
    let secure = serving(FaultServer::start_tls().await).await;
    plain.protect("/go", ann());
    plain.redirect("/go", Redirect::new(302, secure.url(PATH).as_str()));
    secure.protect(PATH, ann());
    let roots = secure.root_certificate().into_iter().collect();
    let start = plain.url("/go");
    let signed = Signed::starting_at(plain, start, roots);

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNotSent));
    assert!(
        signed.authorizations()[1].is_some(),
        "the link's own origin is signed in to"
    );
    assert_eq!(authorizations(&secure), [None]);
}

#[tokio::test]
async fn credentials_bound_to_another_origin_are_not_sent_to_the_link() {
    let signed = support::plain().await;
    signed.server.protect(PATH, ann());
    let elsewhere = bw_core::locator::Locator::parse("https://elsewhere.example.com/").expect("URL");
    let bound_elsewhere = password("ann", "right").bound_to(&elsewhere);

    let probed = signed
        .http
        .probe(
            &signed.source,
            &bound_elsewhere,
            bw_core::request::RequestOptions::default(),
        )
        .await;

    let failure = support::failure(probed.expect_err("not signed in"));
    assert_eq!(failure.detail, Some(FailureDetail::SignInNotSent));
    assert!(signed.authorizations().iter().all(Option::is_none));
}

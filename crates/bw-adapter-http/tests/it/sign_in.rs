//! A server that asks for a sign-in (F-2.6): the job answers with its
//! credentials once asked, in the strongest scheme offered; without
//! usable credentials, or with wrong ones, it fails with `auth_required`
//! and never retries. Each test's requests run one after another on one
//! task, so the server sees them in the order they are sent.

use bw_core::bounded::OriginText;
use bw_core::job::JobErrorKind;
use bw_core::ports::ProtocolPort;
use bw_core::ports::{AuthChallenge, AuthScheme, FailureDetail, Retry};
use bw_core::request::{RequestContext, RequestOptions, Secret};
use bw_testkit::server::{Fault, Scheme, SignIn};

use crate::support::{BODY, PATH, bearer, password, plain};

#[tokio::test]
async fn a_sign_in_the_job_cannot_give_fails_it_for_good() {
    for status in [401, 407] {
        let signed = plain().await;
        signed.server.inject(PATH, Fault::Status(status));

        let failure = signed.probe_failure(&RequestContext::default()).await;

        assert_eq!(failure.kind, JobErrorKind::AuthRequired, "{status}");
        assert_eq!(failure.retry, Retry::Fatal, "{status}");
        assert_eq!(failure.status, Some(status));
    }
}

#[tokio::test]
async fn a_proxy_asking_for_a_sign_in_is_told_apart() {
    let signed = plain().await;
    signed.server.inject(PATH, Fault::Status(407));

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded));
    assert!(signed.authorizations().iter().all(Option::is_none));
}

#[tokio::test]
async fn each_scheme_signs_in_only_after_the_server_asks() {
    let cases = [
        (Scheme::Basic, password("ann", "right"), "Basic "),
        (Scheme::DigestMd5, password("ann", "right"), "Digest "),
        (Scheme::DigestSha256, password("ann", "right"), "Digest "),
        (Scheme::Bearer, bearer("right"), "Bearer "),
    ];
    for (scheme, context, prefix) in cases {
        let signed = plain().await;
        signed
            .server
            .protect(PATH, SignIn::new(&[scheme], "ann", "right"));

        let body = signed.download(&context).await.expect("the download signs in");

        assert_eq!(body, BODY, "{scheme:?}");
        let sent = signed.authorizations();
        assert_eq!(sent.len(), 2, "{scheme:?}");
        assert_eq!(sent[0], None, "{scheme:?} is sent before the server asks");
        assert!(
            sent[1].as_deref().is_some_and(|value| value.starts_with(prefix)),
            "{scheme:?}"
        );
    }
}

#[tokio::test]
async fn a_password_answers_with_the_strongest_scheme_offered() {
    let signed = plain().await;
    let offered = [Scheme::Basic, Scheme::DigestMd5, Scheme::DigestSha256];
    signed.server.protect(PATH, SignIn::new(&offered, "ann", "right"));

    signed
        .download(&password("ann", "right"))
        .await
        .expect("the download signs in");

    let answer = signed.authorizations().pop().flatten().expect("an answer");
    assert!(answer.contains("algorithm=SHA-256"), "{answer}");
}

#[tokio::test]
async fn a_missing_sign_in_says_how_the_server_asked() {
    let signed = plain().await;
    let offered = [Scheme::DigestSha256, Scheme::Basic, Scheme::DigestMd5];
    signed.server.protect(PATH, SignIn::new(&offered, "ann", "right"));

    let failure = signed.probe_failure(&RequestContext::default()).await;

    assert_eq!(failure.kind, JobErrorKind::AuthRequired);
    assert_eq!(failure.detail, Some(FailureDetail::SignInNeeded));
    let challenge = AuthChallenge {
        origin: OriginText::cut(signed.server.url("/").origin().ascii_serialization()),
        schemes: vec![AuthScheme::Digest, AuthScheme::Basic],
        realm: Some("files@example.test".to_owned()),
    };
    assert_eq!(failure.challenge.as_deref(), Some(&challenge));
}

#[tokio::test]
async fn a_wrong_password_is_told_apart_from_a_missing_one() {
    for scheme in [Scheme::Basic, Scheme::DigestSha256, Scheme::Bearer] {
        let signed = plain().await;
        signed
            .server
            .protect(PATH, SignIn::new(&[scheme], "ann", "right"));
        let context = match scheme {
            Scheme::Bearer => bearer("wrong"),
            _ => password("ann", "wrong"),
        };

        let failure = signed.probe_failure(&context).await;

        assert_eq!(failure.detail, Some(FailureDetail::SignInRejected), "{scheme:?}");
        assert_eq!(failure.retry, Retry::Fatal);
        assert_eq!(signed.authorizations().len(), 2, "{scheme:?} is answered once");
    }
}

#[tokio::test]
async fn credentials_of_the_wrong_kind_are_never_sent() {
    let signed = plain().await;
    signed
        .server
        .protect(PATH, SignIn::new(&[Scheme::Bearer], "ann", "right"));

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNeeded));
    assert_eq!(signed.authorizations(), [None]);
}

#[tokio::test]
async fn a_digest_nonce_counts_its_uses_across_requests() {
    let signed = plain().await;
    signed
        .server
        .protect(PATH, SignIn::new(&[Scheme::DigestSha256], "ann", "right"));
    let context = password("ann", "right");

    signed.probe(&context).await;
    signed.download(&context).await.expect("the first range signs in");
    signed
        .download(&context)
        .await
        .expect("the second range signs in");

    let counts: Vec<String> = signed
        .authorizations()
        .iter()
        .flatten()
        .map(|value| param(value, "nc"))
        .collect();
    assert_eq!(counts, ["00000001", "00000002", "00000003"]);
}

#[tokio::test]
async fn a_stale_nonce_is_answered_again_with_the_new_one() {
    let signed = plain().await;
    let sign_in = SignIn {
        nonce_uses: Some(1),
        ..SignIn::new(&[Scheme::DigestMd5], "ann", "right")
    };
    signed.server.protect(PATH, sign_in);
    let context = password("ann", "right");

    signed.probe(&context).await;
    let body = signed.download(&context).await.expect("the range signs in again");

    assert_eq!(body, BODY);
    let nonces: Vec<String> = signed
        .authorizations()
        .iter()
        .flatten()
        .map(|value| param(value, "nonce"))
        .collect();
    assert_eq!(nonces, ["nonce-1", "nonce-1", "nonce-2"]);
}

#[tokio::test]
async fn an_answer_called_stale_is_given_once_more() {
    for (stale_answers, is_signed_in) in [(1, true), (2, false)] {
        let signed = plain().await;
        let sign_in = SignIn {
            stale_answers,
            ..SignIn::new(&[Scheme::DigestSha256], "ann", "right")
        };
        signed.server.protect(PATH, sign_in);

        let context = signed.bound(&password("ann", "right"));
        let probed = signed
            .http
            .probe(&signed.source, &context, RequestOptions::default())
            .await;

        assert_eq!(probed.is_ok(), is_signed_in, "{stale_answers} stale");
        let nonces: Vec<String> = signed
            .authorizations()
            .iter()
            .flatten()
            .map(|value| param(value, "nonce"))
            .collect();
        assert_eq!(nonces, ["nonce-1", "nonce-2"], "{stale_answers} stale");
    }
}

/// The value of `name` in a Digest answer.
fn param(answer: &str, name: &str) -> String {
    let start = answer.find(&format!("{name}=")).expect("the parameter") + name.len() + 1;
    let value = answer[start..].split(',').next().expect("a value");
    value.trim_matches('"').to_owned()
}

#[tokio::test]
async fn a_sign_in_replaces_an_authorization_header_the_job_sets() {
    let signed = plain().await;
    signed
        .server
        .protect(PATH, SignIn::new(&[Scheme::Basic], "ann", "right"));
    let mut context = password("ann", "right");
    context.headers = vec![("Authorization".to_owned(), Secret::new("Custom abc"))];

    signed.probe(&context).await;

    let requests = signed.server.requests();
    let sent: Vec<Vec<&str>> = requests
        .iter()
        .map(|request| {
            let headers = request.headers.iter();
            let named = headers.filter(|(name, _)| name == "authorization");
            named.map(|(_, value)| value.as_str()).collect()
        })
        .collect();
    assert_eq!(sent[0], ["Custom abc"], "the job's own header goes first");
    assert_eq!(sent[1].len(), 1, "one Authorization: {:?}", sent[1]);
    assert!(sent[1][0].starts_with("Basic "), "{:?}", sent[1]);
}

#[tokio::test]
async fn a_realm_is_shown_by_the_text_rule_and_cut_to_length() {
    let signed = plain().await;
    let sign_in = SignIn {
        realm: format!(" Files\tof ann{}", "x".repeat(200)),
        ..SignIn::new(&[Scheme::Basic], "ann", "right")
    };
    signed.server.protect(PATH, sign_in);

    let failure = signed.probe_failure(&RequestContext::default()).await;

    let realm = failure.challenge.expect("the challenge").realm.expect("a realm");
    assert_eq!(realm.chars().count(), AuthChallenge::MAX_REALM_CHARS - 1);
    assert!(realm.starts_with("Filesof annxxx"), "{realm}");
}

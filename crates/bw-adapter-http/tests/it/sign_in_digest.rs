//! Digest as servers ask for it (RFC 7616): with `qop=auth`, as a server of
//! RFC 2069 without it, and the `-sess` forms. The test server checks
//! `opaque`, `qop`, and the form of `nc` as a strict server does. Each
//! test's requests run one after another on one task, so the server sees
//! them in the order they are sent.

use crate::support;

use bw_core::ports::{FailureDetail, ProtocolPort};
use bw_testkit::server::{Scheme, SignIn};

use crate::support::{BODY, password, plain};

/// Signs in to a server offering `sign_in` with a probe and two ranges.
async fn three_requests(sign_in: SignIn) -> Vec<String> {
    let signed = plain().await;
    signed.server.protect(support::PATH, sign_in);
    let context = password("ann", "right");

    signed.probe(&context).await;
    for _ in 0..2 {
        let body = signed.download(&context).await.expect("the range signs in");
        assert_eq!(body, BODY);
    }
    signed.authorizations().into_iter().flatten().collect()
}

#[tokio::test]
async fn a_server_without_qop_is_answered_as_rfc_2069_asks() {
    for scheme in [Scheme::DigestMd5, Scheme::DigestSha256] {
        let sign_in = SignIn {
            has_qop: false,
            ..SignIn::new(&[scheme], "ann", "right")
        };

        let answers = three_requests(sign_in).await;

        assert_eq!(answers.len(), 3, "{scheme:?}");
        for answer in answers {
            for name in ["qop=", "nc=", "cnonce="] {
                assert!(!answer.contains(name), "{scheme:?} sent {name}: {answer}");
            }
        }
    }
}

#[tokio::test]
async fn a_challenge_past_the_size_bound_is_not_answered() {
    let signed = plain().await;
    let sign_in = SignIn {
        realm: "r".repeat(1025),
        ..SignIn::new(&[Scheme::DigestSha256], "ann", "right")
    };
    signed.server.protect(support::PATH, sign_in);

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNeeded));
    assert_eq!(signed.authorizations(), [None]);
}

#[tokio::test]
async fn a_released_source_forgets_how_its_server_asked() {
    let signed = plain().await;
    let sign_in = SignIn {
        nonce_uses: Some(1),
        ..SignIn::new(&[Scheme::DigestSha256], "ann", "right")
    };
    signed.server.protect(support::PATH, sign_in);
    let context = password("ann", "right");
    signed.probe(&context).await;

    signed.http.release(signed.source.id);
    signed.probe(&context).await;

    let sent = signed.authorizations();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[2], None, "the released source answers only once asked again");
}

#[tokio::test]
async fn a_sess_session_keeps_the_key_of_its_first_answer() {
    for scheme in [Scheme::DigestMd5Sess, Scheme::DigestSha256Sess] {
        let answers = three_requests(SignIn::new(&[scheme], "ann", "right")).await;

        assert_eq!(answers.len(), 3, "{scheme:?}");
    }
}

#[tokio::test]
async fn a_sess_challenge_without_qop_is_not_answered() {
    let signed = plain().await;
    let sign_in = SignIn {
        has_qop: false,
        ..SignIn::new(&[Scheme::DigestSha256Sess], "ann", "right")
    };
    signed.server.protect(support::PATH, sign_in);

    let failure = signed.probe_failure(&password("ann", "right")).await;

    assert_eq!(failure.detail, Some(FailureDetail::SignInNeeded));
    assert_eq!(signed.authorizations(), [None]);
}

#[tokio::test]
async fn a_user_name_beyond_ascii_signs_in_with_each_scheme() {
    for scheme in [Scheme::Basic, Scheme::DigestSha256] {
        let signed = plain().await;
        signed
            .server
            .protect(support::PATH, SignIn::new(&[scheme], "Zoë 名前", "right"));

        let body = signed.download(&password("Zoë 名前", "right")).await;

        assert_eq!(body.expect("the download signs in"), BODY, "{scheme:?}");
    }
}

//! Digest as servers ask for it (RFC 7616): with `qop=auth`, as a server of
//! RFC 2069 without it, and the `-sess` forms. The test server checks
//! `opaque`, `qop`, and the form of `nc` as a strict server does. Each
//! test's requests run one after another on one task, so the server sees
//! them in the order they are sent.

mod support;

use bw_testkit::server::{Scheme, SignIn};

use support::{BODY, password, plain};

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

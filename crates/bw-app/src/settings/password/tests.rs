//! The mark's binding and the guard 2b's connector calls: a password is
//! read from the store only for the very proxy it was saved for.

use std::sync::{Arc, Mutex};

use bw_core::ports::{CredentialPort, FailureDetail};
use bw_core::proxy::ProxyKind;
use bw_core::request::CredentialRef;
use bw_testkit::fakes::MemoryCredentials;
use url::Host;

use super::mark::{Mark, binding};
use super::{Held, ProxyPassword};
use crate::ProxyKeys;

fn proxy() -> ProxyKeys {
    ProxyKeys {
        kind: ProxyKind::Http,
        host: Some(Host::Domain("proxy.example".to_owned())),
        port: Some(3128),
        user: Some("person".to_owned()),
        ..ProxyKeys::default()
    }
}

fn reference() -> CredentialRef {
    CredentialRef("proxy.manual:test".to_owned())
}

fn password(credentials: &Arc<MemoryCredentials>, mark: Mark) -> ProxyPassword {
    ProxyPassword(Arc::new(Held {
        credentials: Arc::clone(credentials) as Arc<dyn CredentialPort>,
        reference: reference(),
        calls: tokio::sync::Mutex::default(),
        mark: Mutex::new(mark),
    }))
}

/// The password in the store, formed at run time so that no line of the
/// source reads as one.
fn secret() -> String {
    format!("pr0xy-{}", 6)
}

fn saved_for(proxy: &ProxyKeys) -> Mark {
    Mark {
        is_held: true,
        binding: Some(binding(proxy)),
        ..Mark::default()
    }
}

#[test]
fn the_binding_changes_with_the_kind_the_host_the_port_and_the_user_alone() {
    let changes: [fn(&mut ProxyKeys); 4] = [
        |proxy| proxy.kind = ProxyKind::Socks5,
        |proxy| proxy.host = Some(Host::Domain("other.example".to_owned())),
        |proxy| proxy.port = Some(8080),
        |proxy| proxy.user = Some("someone".to_owned()),
    ];
    let mut unbound = proxy();
    unbound.remote_dns = !unbound.remote_dns;

    for change in changes {
        let mut changed = proxy();
        change(&mut changed);
        assert_ne!(binding(&changed), binding(&proxy()));
    }
    assert_eq!(binding(&unbound), binding(&proxy()));
    assert_eq!(binding(&proxy()).len(), 64, "a SHA-256 in hex");
    assert!(!binding(&proxy()).contains("person"));
}

#[tokio::test]
async fn the_password_saved_for_the_proxy_is_read_at_its_need() {
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.put(&reference().0, &secret());

    let read = password(&credentials, saved_for(&proxy()))
        .to_send(&proxy())
        .await;

    assert_eq!(read.expect("read").expose(), secret());
    assert_eq!(credentials.calls(), 1);
}

#[tokio::test]
async fn a_password_for_another_proxy_or_owed_a_delete_is_never_read() {
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.put(&reference().0, &secret());
    let mut moved = proxy();
    moved.host = Some(Host::Domain("attacker.example".to_owned()));
    let owed = Mark {
        is_held: true,
        ..Mark::default()
    };

    for (mark, proxy) in [
        (saved_for(&proxy()), moved),
        (owed, proxy()),
        (Mark::default(), proxy()),
    ] {
        let refused = password(&credentials, mark).to_send(&proxy).await;

        let failure = refused.map(|_| ()).expect_err("never sent");
        assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded));
    }
    assert_eq!(credentials.calls(), 0, "the store is never read");
}

#[tokio::test]
async fn a_mark_whose_password_is_gone_from_the_store_asks_for_a_sign_in() {
    let credentials = Arc::new(MemoryCredentials::default());

    let refused = password(&credentials, saved_for(&proxy()))
        .to_send(&proxy())
        .await;

    let failure = refused.map(|_| ()).expect_err("none to send");
    assert_eq!(failure.detail, Some(FailureDetail::ProxySignInNeeded));
}

#[test]
fn a_mark_that_does_not_read_as_one_is_owed_a_delete() {
    let read = Mark::read(Some("not a mark"));

    assert!(read.is_owed_a_delete(&proxy()));
    assert!(!read.is_saved_for(&proxy()));
    assert_eq!(Mark::read(None), Mark::default());
}

#[test]
fn a_secret_never_reaches_the_mark() {
    let mark = saved_for(&proxy());
    let written = format!("{:?}", mark.write());

    assert!(!written.contains("person"), "{written}");
    assert!(!written.contains("proxy.example"), "{written}");
}

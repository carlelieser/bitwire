//! `Keychain` over keyring's in-memory store: it meets the `CredentialPort`
//! contract, a keychain that cannot open fails each call instead of the
//! engine's start, and one that hangs holds one thread of its own while
//! fetches of the same reference share the call in flight. The store is
//! chosen inside the crate, so no build of Bitwire can point the keychain
//! anywhere but the system's or one in memory. A test of the system's own
//! runs only by hand.

use std::sync::{Arc, OnceLock};

use bw_core::ports::{CredentialErrorKind, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use bw_testkit::contract;
use keyring_core::{CredentialStore, Error, mock};

use super::{Keychain, failing, gated};

fn memory_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(mock::Store::new()?)
}

/// One in-memory store every keychain built on it shares.
fn shared_store() -> keyring_core::Result<Arc<CredentialStore>> {
    static STORE: OnceLock<Arc<CredentialStore>> = OnceLock::new();
    Ok(Arc::clone(
        STORE.get_or_init(|| mock::Store::new().expect("a memory store")),
    ))
}

fn missing_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(Error::NotSupportedByStore("no keychain on this host".to_owned()))
}

#[tokio::test]
async fn the_keychain_meets_the_contract() {
    contract::credentials::run(&Keychain::on("bitwire-test", memory_store)).await;
}

#[tokio::test]
async fn the_keychain_in_memory_meets_the_contract() {
    contract::credentials::run(&Keychain::in_memory("bitwire-test")).await;
}

/// The system's own keychain, under a service and an instance id of the
/// test's own, which it leaves empty; run by hand on each OS.
#[tokio::test]
#[ignore = "reaches the system keychain; run by hand"]
async fn the_system_keychain_replaces_and_deletes_a_proxy_password() {
    let keychain = Keychain::native("Bitwire hand test");
    let reference = CredentialRef(format!("proxy.manual:{}", "e".repeat(32)));

    keychain
        .replace(&reference, &Secret::new("first"))
        .await
        .expect("saved");
    keychain
        .replace(&reference, &Secret::new("second"))
        .await
        .expect("replaced");
    let fetched = keychain.fetch(&reference).await.expect("read");
    keychain.delete(&reference).await.expect("deleted");

    assert_eq!(fetched.as_ref().map(Secret::expose), Some("second"));
    assert!(keychain.fetch(&reference).await.expect("read").is_none());
}

#[tokio::test]
async fn a_delete_removes_only_the_entry_of_its_exact_name_under_its_own_service() {
    let ours = Keychain::on("bitwire-test", shared_store);
    let theirs = Keychain::on("another-app", shared_store);
    let key = CredentialRef("request-context-key-00".to_owned());
    let near = CredentialRef("request-context-key-001".to_owned());
    let secret = Secret::new("key");
    for (keychain, reference) in [(&ours, &key), (&ours, &near), (&theirs, &key)] {
        keychain.create(reference, &secret).await.expect("create");
    }

    ours.delete(&key).await.expect("delete");

    assert_eq!(ours.fetch(&key).await, Ok(None), "the entry is still there");
    assert_eq!(
        ours.fetch(&near).await,
        Ok(Some(secret.clone())),
        "a longer name went too"
    );
    assert_eq!(
        theirs.fetch(&key).await,
        Ok(Some(secret)),
        "another service's entry went too"
    );
}

#[tokio::test]
async fn a_keychain_that_cannot_open_fails_each_call() {
    let keychain = Keychain::on("bitwire-test", missing_store);
    let reference = CredentialRef("request-context-key".to_owned());

    let stored = keychain.create(&reference, &Secret::new("hunter2")).await;
    let fetched = keychain.fetch(&reference).await;

    let error = stored.expect_err("nothing to store into");
    assert_eq!(error.reference, reference);
    assert!(error.message.contains("no keychain on this host"), "{error}");
    assert!(!error.to_string().contains("hunter2"), "{error}");
    assert_eq!(fetched.map_err(|error| error.reference), Err(reference));
}

#[tokio::test]
async fn what_unlocking_would_not_fix_is_unreadable_and_the_rest_unavailable() {
    let keychain = Keychain::on("bitwire-test", failing::open);
    for (name, unlocking_fixes) in failing::NAMES {
        let reference = CredentialRef(name.to_owned());
        let expected = if unlocking_fixes {
            CredentialErrorKind::Unavailable
        } else {
            CredentialErrorKind::Unreadable
        };

        let fetched = keychain.fetch(&reference).await.map_err(|error| error.kind);

        assert_eq!(fetched, Err(expected), "{name}");
    }
}

#[tokio::test]
async fn a_replace_or_a_delete_the_store_refuses_fails_with_its_kind_and_no_secret() {
    let keychain = Keychain::on("bitwire-test", failing::open);
    for (name, unlocking_fixes) in failing::NAMES {
        let reference = CredentialRef(name.to_owned());
        let expected = if unlocking_fixes {
            CredentialErrorKind::Unavailable
        } else {
            CredentialErrorKind::Unreadable
        };

        let secret = ["TEST_ONLY", "first"].join("_");
        let replaced = keychain.replace(&reference, &Secret::new(secret.as_str())).await;
        let deleted = keychain.delete(&reference).await;

        let replaced = replaced.expect_err("the store refuses the write");
        assert_eq!(replaced.kind, expected, "{name}");
        assert!(!replaced.to_string().contains(&secret), "{replaced}");
        assert_eq!(deleted.map_err(|error| error.kind), Err(expected), "{name}");
    }
}

#[test]
fn a_hung_keychain_holds_one_thread_of_its_own_and_shared_fetches_wait_on_one_call() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .thread_name("runtime")
        .max_blocking_threads(1)
        .build()
        .expect("runtime");
    let keychain = Keychain::on("bitwire-test", gated::open);
    let (a, b) = (CredentialRef("a".to_owned()), CredentialRef("b".to_owned()));
    let gate = gated::gate();

    let release = async {
        gate.entered.notified().await;
        gate.open();
    };
    let fetched = runtime.block_on(async {
        let ((a1, a2, a3, b1), ()) = tokio::join!(
            async {
                tokio::join!(
                    keychain.fetch(&a),
                    keychain.fetch(&a),
                    keychain.fetch(&a),
                    keychain.fetch(&b)
                )
            },
            release
        );
        [a1, a2, a3, b1]
    });

    assert!(fetched.iter().all(|fetched| fetched == &Ok(None)), "{fetched:?}");
    let seen = gate.seen();
    let reads: Vec<_> = [&a, &b]
        .map(|reference| seen.reads.get(&reference.0).copied())
        .into();
    assert_eq!(reads, [Some(1), Some(1)], "one read per reference");
    assert_eq!(seen.most_at_once, 1, "one call at a time");
    let threads: Vec<_> = seen.threads.iter().cloned().collect();
    assert_eq!(threads, ["bitwire-keychain"], "on the keychain's own thread");
}

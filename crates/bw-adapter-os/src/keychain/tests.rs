//! `Keychain` over keyring's in-memory store: it meets the `CredentialPort`
//! contract, and a keychain that cannot open fails each call instead of
//! the engine's start. The store is chosen inside the crate, so no build
//! of Bitwire can point the keychain anywhere but the system's.

use std::sync::Arc;

use bw_core::ports::CredentialPort;
use bw_core::request::{CredentialRef, Secret};
use bw_testkit::contract;
use keyring_core::{CredentialStore, Error, mock};

use super::Keychain;

fn memory_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(mock::Store::new()?)
}

fn missing_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(Error::NotSupportedByStore("no keychain on this host".to_owned()))
}

#[tokio::test]
async fn the_keychain_meets_the_contract() {
    contract::credentials::run(&Keychain::on("bitwire-test", memory_store)).await;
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

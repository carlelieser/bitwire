//! `CredentialPort`: a created secret reads back exactly under its own
//! reference, a second create under it is refused and changes nothing, and
//! an unknown reference has none. A replace takes the place of an entry or
//! makes one; a delete removes its own entry alone, and deleting an absent
//! one is no failure.

use bw_core::ports::{CredentialErrorKind, CredentialPort};
use bw_core::request::{CredentialRef, Secret};

/// Runs the suite; `credentials` must hold nothing under the suite's references.
pub async fn run(credentials: &dyn CredentialPort) {
    let key = CredentialRef("bitwire-contract-key".to_owned());
    let other = CredentialRef("bitwire-contract-other".to_owned());
    creates(credentials, &key, &other).await;
    replaces(credentials, &key, &other).await;
    deletes(credentials, &key, &other).await;
}

async fn creates(credentials: &dyn CredentialPort, key: &CredentialRef, other: &CredentialRef) {
    assert_eq!(
        fetch(credentials, key).await,
        None,
        "an unknown reference has no secret"
    );

    let first = Secret::new("first secret");
    credentials
        .create(key, &first)
        .await
        .unwrap_or_else(|error| panic!("create failed: {error}"));
    assert_eq!(
        fetch(credentials, key).await,
        Some(first.clone()),
        "the secret reads back exactly"
    );

    let again = credentials.create(key, &Secret::new("second secret")).await;
    assert_eq!(
        again.map_err(|error| error.kind),
        Err(CredentialErrorKind::Exists)
    );
    assert_eq!(
        fetch(credentials, key).await,
        Some(first),
        "a refused create leaves the entry as it was"
    );
    assert_eq!(
        fetch(credentials, other).await,
        None,
        "a secret belongs to its own reference"
    );
}

async fn replaces(credentials: &dyn CredentialPort, key: &CredentialRef, other: &CredentialRef) {
    let replacing = Secret::new("replacing secret");
    credentials
        .replace(key, &replacing)
        .await
        .unwrap_or_else(|error| panic!("replace failed: {error}"));
    assert_eq!(
        fetch(credentials, key).await,
        Some(replacing),
        "a replace takes the place of the entry"
    );

    let made = Secret::new("made by a replace");
    credentials
        .replace(other, &made)
        .await
        .unwrap_or_else(|error| panic!("replace failed: {error}"));
    assert_eq!(
        fetch(credentials, other).await,
        Some(made),
        "a replace makes an entry where there is none"
    );
}

async fn deletes(credentials: &dyn CredentialPort, key: &CredentialRef, other: &CredentialRef) {
    delete(credentials, key).await;
    assert_eq!(fetch(credentials, key).await, None, "a deleted entry is gone");
    assert!(
        fetch(credentials, other).await.is_some(),
        "a delete removes its own entry alone"
    );

    delete(credentials, key).await;
    delete(credentials, other).await;
    assert_eq!(fetch(credentials, other).await, None, "every entry is gone");
}

async fn delete(credentials: &dyn CredentialPort, reference: &CredentialRef) {
    credentials
        .delete(reference)
        .await
        .unwrap_or_else(|error| panic!("delete failed: {error}"));
}

async fn fetch(credentials: &dyn CredentialPort, reference: &CredentialRef) -> Option<Secret> {
    credentials
        .fetch(reference)
        .await
        .unwrap_or_else(|error| panic!("fetch failed: {error}"))
}

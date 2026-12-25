//! `CredentialPort`: a created secret reads back exactly under its own
//! reference, a second create under it is refused and changes nothing, an
//! unknown reference has none, and a delete removes exactly its own
//! reference's entry, an absent one included. A replace makes an entry or
//! takes the place of one, under its own reference alone.

use bw_core::ports::{CredentialErrorKind, CredentialPort};
use bw_core::request::{CredentialRef, Secret};

/// Runs the suite; `credentials` must hold nothing under the suite's references.
pub async fn run(credentials: &dyn CredentialPort) {
    let key = CredentialRef("bitwire-contract-key".to_owned());
    let other = CredentialRef("bitwire-contract-other".to_owned());
    creates(credentials, &key, &other).await;
    replaces(credentials, &key, &other).await;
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
    deletes(credentials, key, other).await;
}

/// `key` holds a secret and `other` none.
async fn deletes(credentials: &dyn CredentialPort, key: &CredentialRef, other: &CredentialRef) {
    let near = CredentialRef(format!("{}-near", key.0));
    let kept = Secret::new("kept secret");
    credentials
        .create(&near, &kept)
        .await
        .unwrap_or_else(|error| panic!("create failed: {error}"));
    let deleted = credentials.delete(other).await;
    assert_eq!(deleted, Ok(()), "deleting an absent entry is no failure");
    delete(credentials, key).await;
    assert_eq!(fetch(credentials, key).await, None, "the entry is gone");
    assert_eq!(
        fetch(credentials, &near).await,
        Some(kept),
        "a delete removes its own reference's entry only"
    );
}

/// `key` and `other` hold none.
async fn replaces(credentials: &dyn CredentialPort, key: &CredentialRef, other: &CredentialRef) {
    let made = Secret::new("made by a replace");
    replace(credentials, key, &made).await;
    assert_eq!(
        fetch(credentials, key).await,
        Some(made),
        "a replace makes an entry where there is none"
    );

    let replacing = Secret::new("replacing secret");
    replace(credentials, key, &replacing).await;
    assert_eq!(
        fetch(credentials, key).await,
        Some(replacing),
        "a replace takes the place of the entry"
    );
    assert_eq!(
        fetch(credentials, other).await,
        None,
        "a replace writes its own reference alone"
    );
    delete(credentials, key).await;
}

async fn replace(credentials: &dyn CredentialPort, reference: &CredentialRef, secret: &Secret) {
    credentials
        .replace(reference, secret)
        .await
        .unwrap_or_else(|error| panic!("replace failed: {error}"));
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

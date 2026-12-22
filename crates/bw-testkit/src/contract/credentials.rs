//! `CredentialPort`: a created secret reads back exactly under its own
//! reference, a second create under it is refused and changes nothing, and
//! an unknown reference has none.

use bw_core::ports::{CredentialErrorKind, CredentialPort};
use bw_core::request::{CredentialRef, Secret};

/// Runs the suite; `credentials` must hold nothing under the suite's references.
pub async fn run(credentials: &dyn CredentialPort) {
    let key = CredentialRef("bitwire-contract-key".to_owned());
    let other = CredentialRef("bitwire-contract-other".to_owned());
    assert_eq!(
        fetch(credentials, &key).await,
        None,
        "an unknown reference has no secret"
    );

    let first = Secret::new("first secret");
    credentials
        .create(&key, &first)
        .await
        .unwrap_or_else(|error| panic!("create failed: {error}"));
    assert_eq!(
        fetch(credentials, &key).await,
        Some(first.clone()),
        "the secret reads back exactly"
    );

    let again = credentials.create(&key, &Secret::new("second secret")).await;
    assert_eq!(
        again.map_err(|error| error.kind),
        Err(CredentialErrorKind::Exists)
    );
    assert_eq!(
        fetch(credentials, &key).await,
        Some(first),
        "a refused create leaves the entry as it was"
    );
    assert_eq!(
        fetch(credentials, &other).await,
        None,
        "a secret belongs to its own reference"
    );
}

async fn fetch(credentials: &dyn CredentialPort, reference: &CredentialRef) -> Option<Secret> {
    credentials
        .fetch(reference)
        .await
        .unwrap_or_else(|error| panic!("fetch failed: {error}"))
}

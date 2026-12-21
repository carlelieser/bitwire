//! `CredentialPort`: a stored secret reads back exactly under its own
//! reference, a later one replaces it, and an unknown reference has none.

use bw_core::ports::CredentialPort;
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

    for value in ["first secret", "second secret"] {
        let secret = Secret::new(value);
        credentials
            .store(&key, &secret)
            .await
            .unwrap_or_else(|error| panic!("store failed: {error}"));
        assert_eq!(
            fetch(credentials, &key).await,
            Some(secret),
            "the latest secret reads back exactly"
        );
    }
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

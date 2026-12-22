//! The key request contexts are sealed under, as the credential store holds it.

use bw_core::ports::{AdapterFailure, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key, KeyInit};

/// Where the credential store keeps the key.
const KEY: &str = "request-context-key";

use super::{unavailable, unreadable};

pub(super) async fn load_or_make(
    credentials: &dyn CredentialPort,
) -> Result<XChaCha20Poly1305, AdapterFailure> {
    let reference = CredentialRef(KEY.to_owned());
    let stored = credentials
        .fetch(&reference)
        .await
        .map_err(|error| unavailable(&error))?;
    if let Some(stored) = stored {
        let malformed = || unreadable("the stored key is not 32 bytes of hex");
        let bytes = hex::decode(stored.expose()).map_err(|_| malformed())?;
        return XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| malformed());
    }
    let key = Key::<XChaCha20Poly1305>::generate();
    let encoded = Secret::new(hex::encode(key));
    credentials
        .store(&reference, &encoded)
        .await
        .map_err(|error| unavailable(&error))?;
    Ok(XChaCha20Poly1305::new(&key))
}

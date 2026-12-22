//! The key request contexts are sealed under, as the credential store holds it.

use bw_core::ports::{CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key, KeyInit};

/// Where the credential store keeps the key.
const KEY: &str = "request-context-key";

pub(super) async fn load_or_make(
    credentials: &dyn CredentialPort,
) -> Result<XChaCha20Poly1305, CredentialError> {
    let reference = CredentialRef(KEY.to_owned());
    if let Some(stored) = credentials.fetch(&reference).await? {
        let malformed = || CredentialError::new(&reference, "the stored key is not 32 bytes of hex");
        let bytes = hex::decode(stored.expose()).map_err(|_| malformed())?;
        return XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| malformed());
    }
    let key = Key::<XChaCha20Poly1305>::generate();
    let encoded = Secret::new(hex::encode(key));
    credentials.store(&reference, &encoded).await?;
    Ok(XChaCha20Poly1305::new(&key))
}

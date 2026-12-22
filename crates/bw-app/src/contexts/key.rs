//! The key request contexts are sealed under. The credential store holds it
//! under a name that carries the data folder's key id, which the database
//! keeps, so each data folder has its own key and a moved one keeps it.

use std::sync::Arc;

use bw_core::ports::{AdapterFailure, CredentialPort, StateError, StatePort, StateWrite};
use bw_core::request::{CredentialRef, Secret};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key, KeyInit};
use zeroize::{Zeroize, Zeroizing};

use super::{unavailable, unreadable};

/// The setting that holds the data folder's key id.
const KEY_ID_SETTING: &str = "contexts.key_id";
/// The start of the key's name in the credential store; the key id follows.
const KEY_NAME: &str = "request-context-key";

pub(super) struct Keys {
    pub credentials: Arc<dyn CredentialPort>,
    pub state: Arc<dyn StatePort>,
}

impl Keys {
    /// The key to seal a new context under. It is made only while no
    /// context is stored, so a key the store cannot find never replaces
    /// the one the stored contexts were sealed under.
    pub async fn for_sealing(&self) -> Result<XChaCha20Poly1305, AdapterFailure> {
        let id = match self.key_id().await? {
            Some(id) => id,
            None => self.new_key_id().await?,
        };
        let reference = reference(&id);
        if let Some(cipher) = self.fetch(&reference).await? {
            return Ok(cipher);
        }
        let has_contexts = self.state.has_request_contexts().await.map_err(state_failure)?;
        if has_contexts {
            return Err(unreadable(
                "the key the saved contexts were sealed under is missing",
            ));
        }
        self.make(&reference).await
    }

    /// The key a stored context was sealed under; never made here.
    pub async fn for_opening(&self) -> Result<XChaCha20Poly1305, AdapterFailure> {
        let id = self
            .key_id()
            .await?
            .ok_or_else(|| unreadable("no key was ever made for this data folder"))?;
        self.fetch(&reference(&id))
            .await?
            .ok_or_else(|| unreadable("the key is missing from the credential store"))
    }

    async fn key_id(&self) -> Result<Option<String>, AdapterFailure> {
        self.state.setting(KEY_ID_SETTING).await.map_err(state_failure)
    }

    async fn new_key_id(&self) -> Result<String, AdapterFailure> {
        let id = format!("{:032x}", fastrand::u128(..));
        let write = StateWrite::PutSetting {
            key: KEY_ID_SETTING.to_owned(),
            value: id.clone(),
        };
        self.state.commit(vec![write]).await.map_err(state_failure)?;
        Ok(id)
    }

    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<XChaCha20Poly1305>, AdapterFailure> {
        let stored = self
            .credentials
            .fetch(reference)
            .await
            .map_err(|error| unavailable(&error))?;
        stored.map(|stored| parse(&stored)).transpose()
    }

    async fn make(&self, reference: &CredentialRef) -> Result<XChaCha20Poly1305, AdapterFailure> {
        let mut key = Key::<XChaCha20Poly1305>::generate();
        let encoded = Secret::new(hex::encode(key.as_slice()));
        let cipher = XChaCha20Poly1305::new(&key);
        key.as_mut_slice().zeroize();
        self.credentials
            .store(reference, &encoded)
            .await
            .map_err(|error| unavailable(&error))?;
        Ok(cipher)
    }
}

fn reference(id: &str) -> CredentialRef {
    CredentialRef(format!("{KEY_NAME}-{id}"))
}

fn parse(stored: &Secret) -> Result<XChaCha20Poly1305, AdapterFailure> {
    let malformed = || unreadable("the stored key is not 32 bytes of hex");
    let bytes = Zeroizing::new(hex::decode(stored.expose()).map_err(|_| malformed())?);
    XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| malformed())
}

fn state_failure(error: StateError) -> AdapterFailure {
    AdapterFailure::new(
        bw_core::job::JobErrorKind::Storage,
        bw_core::ports::Retry::Fatal,
        error.to_string(),
    )
}

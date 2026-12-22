//! The keys request contexts are sealed under. The credential store holds
//! each under a name that carries its key id, and each sealed row names the
//! key it was sealed under, so a row always opens with its own key. The
//! database's `contexts.key_id` names the key new rows are sealed under.

use std::sync::Arc;

use bw_core::ports::{
    AdapterFailure, CredentialErrorKind, CredentialPort, StateError, StatePort, StateWrite,
};
use bw_core::request::{CredentialRef, Secret};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key, KeyInit};
use zeroize::{Zeroize, Zeroizing};

use super::{unavailable, unreadable};

/// The setting that names the key new rows are sealed under.
const KEY_ID_SETTING: &str = "contexts.key_id";
/// The start of a key's name in the credential store; the key id follows.
const KEY_NAME: &str = "request-context-key";

/// 128 random bits that name a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeyId(pub [u8; 16]);

impl KeyId {
    fn fresh() -> Self {
        Self(fastrand::u128(..).to_be_bytes())
    }

    fn parse(text: &str) -> Option<Self> {
        let bytes = hex::decode(text).ok()?;
        bytes.try_into().ok().map(Self)
    }

    fn reference(self) -> CredentialRef {
        CredentialRef(format!("{KEY_NAME}-{}", hex::encode(self.0)))
    }
}

pub(super) struct Keys {
    pub credentials: Arc<dyn CredentialPort>,
    pub state: Arc<dyn StatePort>,
}

impl Keys {
    /// The key to seal a new context under: the one `contexts.key_id`
    /// names, or, when the credential store has none under that name, a new
    /// key under a fresh id. A new key never replaces an entry the store
    /// holds, so rows sealed under an older key keep it.
    pub async fn for_sealing(&self) -> Result<(KeyId, XChaCha20Poly1305), AdapterFailure> {
        if let Some(id) = self.current().await? {
            if let Some(cipher) = self.fetch(id).await? {
                return Ok((id, cipher));
            }
        }
        let id = KeyId::fresh();
        let cipher = self.make(id).await?;
        let write = StateWrite::PutSetting {
            key: KEY_ID_SETTING.to_owned(),
            value: hex::encode(id.0),
        };
        self.state.commit(vec![write]).await.map_err(state_failure)?;
        Ok((id, cipher))
    }

    /// The key `id` names; never made here.
    pub async fn for_opening(&self, id: KeyId) -> Result<XChaCha20Poly1305, AdapterFailure> {
        self.fetch(id)
            .await?
            .ok_or_else(|| unreadable("the key it was sealed under is missing from the credential store"))
    }

    async fn current(&self) -> Result<Option<KeyId>, AdapterFailure> {
        let setting = self.state.setting(KEY_ID_SETTING).await.map_err(state_failure)?;
        Ok(setting.as_deref().and_then(KeyId::parse))
    }

    async fn fetch(&self, id: KeyId) -> Result<Option<XChaCha20Poly1305>, AdapterFailure> {
        let stored = self
            .credentials
            .fetch(&id.reference())
            .await
            .map_err(|error| unavailable(&error))?;
        stored.map(|stored| parse(&stored)).transpose()
    }

    async fn make(&self, id: KeyId) -> Result<XChaCha20Poly1305, AdapterFailure> {
        let mut key = Key::<XChaCha20Poly1305>::generate();
        let encoded = Secret::new(hex::encode(key.as_slice()));
        let cipher = XChaCha20Poly1305::new(&key);
        key.as_mut_slice().zeroize();
        let created = self.credentials.create(&id.reference(), &encoded).await;
        created.map_err(|error| match error.kind {
            CredentialErrorKind::Exists => unreadable("a key of the new key's name is already stored"),
            CredentialErrorKind::Unavailable => unavailable(&error),
        })?;
        Ok(cipher)
    }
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

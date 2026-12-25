//! Each sealed row names the key it was sealed under, so a row always opens
//! with its own key. A new key's id is marked pending from before its create
//! until a row names it or its delete succeeds, so a key a failed create left
//! behind is found again (#554).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::{
    AdapterFailure, ClockPort, CredentialError, CredentialErrorKind, CredentialPort, StatePort, StateWrite,
};
use bw_core::request::{CredentialRef, Secret};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Generate, Key, KeyInit};
use zeroize::{Zeroize, Zeroizing};

use super::{unavailable, unreadable};
use crate::AppError;

const KEY_ID_SETTING: &str = "contexts.key_id";
/// The engine mark that holds the id of a key whose create may have
/// stored it without the row naming it.
const PENDING_SETTING: &str = "contexts.key_pending";
pub(crate) const DEADLINE: Duration = Duration::from_secs(10);
const KEY_NAME: &str = "request-context-key";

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
    pub clock: Arc<dyn ClockPort>,
}

impl Keys {
    /// A new key never replaces an entry the store holds, so rows sealed
    /// under an older key keep it, and no create starts while an earlier
    /// one's key may be left in the store. A database failure is the
    /// engine's own, so it is not reported as the credential store's.
    pub async fn for_sealing(&self) -> Result<(KeyId, XChaCha20Poly1305), AppError> {
        if let Some(id) = self.current().await?
            && let Some(cipher) = self.fetch(id).await.map_err(AppError::Credentials)?
        {
            return Ok((id, cipher));
        }
        self.settle_pending().await?;
        let id = KeyId::fresh();
        self.state.commit(vec![put(PENDING_SETTING, id)]).await?;
        let cipher = self.make(id).await.map_err(AppError::Credentials)?;
        let pending = StateWrite::DeleteSetting(PENDING_SETTING.to_owned());
        self.state.commit(vec![put(KEY_ID_SETTING, id), pending]).await?;
        Ok((id, cipher))
    }

    /// Deletes the key a create may have left, unless the row names it,
    /// and clears its mark. A delete that fails leaves the mark.
    pub async fn settle_pending(&self) -> Result<(), AppError> {
        let Some(pending) = self.state.setting(PENDING_SETTING).await? else {
            return Ok(());
        };
        let current = self.state.setting(KEY_ID_SETTING).await?;
        let is_named = current.as_deref() == Some(pending.as_str());
        if let Some(id) = KeyId::parse(&pending).filter(|_| !is_named) {
            let reference = id.reference();
            let deleted = self
                .bounded(&reference, self.credentials.delete(&reference))
                .await;
            deleted.map_err(|error| AppError::Credentials(unavailable(&error)))?;
        }
        let cleared = StateWrite::DeleteSetting(PENDING_SETTING.to_owned());
        self.state.commit(vec![cleared]).await?;
        Ok(())
    }

    /// Never makes a key.
    pub async fn for_opening(&self, id: KeyId) -> Result<XChaCha20Poly1305, AdapterFailure> {
        self.fetch(id)
            .await?
            .ok_or_else(|| unreadable("the key it was sealed under is missing from the credential store"))
    }

    async fn current(&self) -> Result<Option<KeyId>, AppError> {
        let setting = self.state.setting(KEY_ID_SETTING).await?;
        Ok(setting.as_deref().and_then(KeyId::parse))
    }

    async fn fetch(&self, id: KeyId) -> Result<Option<XChaCha20Poly1305>, AdapterFailure> {
        let reference = id.reference();
        let stored = self
            .bounded(&reference, self.credentials.fetch(&reference))
            .await
            .map_err(|error| credential_failure(&error))?;
        stored.map(|stored| parse(&stored)).transpose()
    }

    async fn make(&self, id: KeyId) -> Result<XChaCha20Poly1305, AdapterFailure> {
        let mut key = Key::<XChaCha20Poly1305>::generate();
        let encoded = Secret::new(hex::encode(key.as_slice()));
        let cipher = XChaCha20Poly1305::new(&key);
        key.as_mut_slice().zeroize();
        let reference = id.reference();
        let created = self.credentials.create(&reference, &encoded);
        let created = self.bounded(&reference, created).await;
        created.map_err(|error| credential_failure(&error))?;
        Ok(cipher)
    }

    async fn bounded<T>(
        &self,
        reference: &CredentialRef,
        call: impl Future<Output = Result<T, CredentialError>>,
    ) -> Result<T, CredentialError> {
        tokio::select! {
            biased;
            answered = call => answered,
            () = self.clock.sleep(DEADLINE) => {
                Err(CredentialError::new(reference, "it did not answer within 10 s"))
            }
        }
    }
}

fn put(key: &str, id: KeyId) -> StateWrite {
    StateWrite::PutSetting {
        key: key.to_owned(),
        value: hex::encode(id.0),
    }
}

fn parse(stored: &Secret) -> Result<XChaCha20Poly1305, AdapterFailure> {
    let malformed = || unreadable("the stored key is not 32 bytes of hex");
    let bytes = Zeroizing::new(hex::decode(stored.expose()).map_err(|_| malformed())?);
    XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| malformed())
}

/// A locked or missing store is unavailable; one that holds something it
/// cannot hand back as the key, which unlocking does not change, is
/// unreadable.
fn credential_failure(error: &CredentialError) -> AdapterFailure {
    match error.kind {
        CredentialErrorKind::Unavailable => unavailable(error),
        CredentialErrorKind::Unreadable => unreadable(&format!(
            "the credential store cannot hand back the key: {}",
            error.message
        )),
        CredentialErrorKind::Exists => unreadable("a key of the new key's name is already stored"),
    }
}

//! Request contexts at rest (ARCHITECTURE §5): each job's is sealed with
//! XChaCha20-Poly1305, a random nonce, and the job id as associated data,
//! under one key held by the credential store. The key is made the first
//! time the engine needs it.

mod key;
mod plain;

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, CredentialError, CredentialPort, Retry, SealedContext};
use bw_core::request::RequestContext;
use chacha20poly1305::aead::{Aead, Generate, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use tokio::sync::OnceCell;

use self::plain::Plain;
use crate::AppError;

pub(crate) struct Contexts {
    credentials: Arc<dyn CredentialPort>,
    cipher: OnceCell<XChaCha20Poly1305>,
}

impl Contexts {
    pub fn new(credentials: Arc<dyn CredentialPort>) -> Self {
        Self {
            credentials,
            cipher: OnceCell::new(),
        }
    }

    pub async fn seal(&self, job: JobId, context: &RequestContext) -> Result<SealedContext, AppError> {
        let cipher = self.cipher().await.map_err(AppError::Credentials)?;
        let plain = serde_json::to_vec(&Plain::from(context)).expect("a context serializes");
        let nonce = XNonce::generate();
        let aad = job.to_string();
        let payload = Payload {
            msg: &plain,
            aad: aad.as_bytes(),
        };
        let ciphertext = cipher
            .encrypt(&nonce, payload)
            .expect("a context is far below the cipher's limit");
        Ok(SealedContext {
            nonce: nonce.to_vec(),
            ciphertext,
        })
    }

    /// The job's context. One that cannot be read back, because the key is
    /// gone or the row was altered, fails the job with `auth_required`.
    pub async fn open(&self, job: JobId, sealed: &SealedContext) -> Result<RequestContext, AdapterFailure> {
        let cipher = self.cipher().await.map_err(|error| unreadable(&error))?;
        let nonce =
            XNonce::try_from(sealed.nonce.as_slice()).map_err(|_| unreadable("its nonce is damaged"))?;
        let aad = job.to_string();
        let payload = Payload {
            msg: &sealed.ciphertext,
            aad: aad.as_bytes(),
        };
        let plain = cipher
            .decrypt(&nonce, payload)
            .map_err(|_| unreadable("the key does not open it"))?;
        let plain: Plain = serde_json::from_slice(&plain).map_err(|_| unreadable("it is damaged"))?;
        plain
            .into_context()
            .ok_or_else(|| unreadable("its referrer is damaged"))
    }

    async fn cipher(&self) -> Result<&XChaCha20Poly1305, CredentialError> {
        self.cipher
            .get_or_try_init(|| key::load_or_make(&*self.credentials))
            .await
    }
}

fn unreadable(reason: impl std::fmt::Display) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::AuthRequired,
        Retry::Fatal,
        format!("the job's saved cookies and headers cannot be read: {reason}"),
    )
}

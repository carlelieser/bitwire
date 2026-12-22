//! Request contexts at rest (ARCHITECTURE §5): each job's is sealed with
//! XChaCha20-Poly1305, a random nonce, and the job id as associated data,
//! under one key held by the credential store. The key is made the first
//! time the engine needs it.

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, CredentialError, CredentialPort, Retry, SealedContext};
use bw_core::request::{CredentialRef, RequestContext, Secret};
use chacha20poly1305::aead::{Aead, Generate, Key, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;
use url::Url;

use crate::AppError;

/// Where the credential store keeps the key.
const KEY: &str = "request-context-key";

pub(crate) struct Contexts {
    credentials: Arc<dyn CredentialPort>,
    cipher: OnceCell<XChaCha20Poly1305>,
    /// Held from opening a stored context to storing its change, so two
    /// `job.update`s never both start from the same one.
    pub editing: tokio::sync::Mutex<()>,
}

/// A context as it is encrypted.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plain {
    cookies: Option<Secret>,
    headers: Vec<(String, Secret)>,
    referrer: Option<String>,
    user_agent: Option<String>,
    credential: Option<String>,
    answers: Vec<(String, Secret)>,
}

impl Contexts {
    pub fn new(credentials: Arc<dyn CredentialPort>) -> Self {
        Self {
            credentials,
            cipher: OnceCell::new(),
            editing: tokio::sync::Mutex::default(),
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
        self.cipher.get_or_try_init(|| self.load_or_make()).await
    }

    async fn load_or_make(&self) -> Result<XChaCha20Poly1305, CredentialError> {
        let reference = CredentialRef(KEY.to_owned());
        if let Some(stored) = self.credentials.fetch(&reference).await? {
            let malformed = || CredentialError::new(&reference, "the stored key is not 32 bytes of hex");
            let bytes = hex::decode(stored.expose()).map_err(|_| malformed())?;
            return XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| malformed());
        }
        let key = Key::<XChaCha20Poly1305>::generate();
        let encoded = Secret::new(hex::encode(key));
        self.credentials.store(&reference, &encoded).await?;
        Ok(XChaCha20Poly1305::new(&key))
    }
}

fn unreadable(reason: impl std::fmt::Display) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::AuthRequired,
        Retry::Fatal,
        format!("the job's saved cookies and headers cannot be read: {reason}"),
    )
}

impl From<&RequestContext> for Plain {
    fn from(context: &RequestContext) -> Self {
        Self {
            cookies: context.cookies.clone(),
            headers: context.headers.clone(),
            referrer: context.referrer.as_ref().map(ToString::to_string),
            user_agent: context.user_agent.clone(),
            credential: context.credential.as_ref().map(|reference| reference.0.clone()),
            answers: context.answers.clone(),
        }
    }
}

impl Plain {
    fn into_context(self) -> Option<RequestContext> {
        let referrer = self.referrer.as_deref().map(Url::parse).transpose().ok()?;
        Some(RequestContext {
            cookies: self.cookies,
            headers: self.headers,
            referrer,
            user_agent: self.user_agent,
            credential: self.credential.map(CredentialRef),
            answers: self.answers,
        })
    }
}

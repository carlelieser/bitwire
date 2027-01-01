//! The associated data binds the format version, the key id, the context's
//! revision, and the job id. A row opens only with the key it names, and a
//! key is made only to seal, never to open.

mod format;
mod key;
mod plain;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bw_core::job::JobErrorKind;
use bw_core::ports::{
    AdapterFailure, CredentialError, CredentialPort, FailureDetail, JobRecord, Retry, SealedContext,
    StateWrite,
};
use bw_core::request::RequestContext;
use chacha20poly1305::aead::{Aead, Generate, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use tokio::sync::OnceCell;
use zeroize::Zeroizing;

use self::format::{Header, Unknown};
use self::key::{KeyId, Keys};
use self::plain::Plain;
use crate::AppError;
use crate::jobs::Jobs;

pub(crate) const FIRST_REVISION: u32 = 0;

pub(crate) struct Contexts {
    keys: Keys,
    sealing: OnceCell<(KeyId, XChaCha20Poly1305)>,
    opening: Mutex<HashMap<KeyId, XChaCha20Poly1305>>,
    /// Held from opening a stored context to storing its change, so two
    /// `job.update`s never both start from the same one.
    pub editing: tokio::sync::Mutex<()>,
}

impl Contexts {
    pub fn new(credentials: Arc<dyn CredentialPort>, jobs: &Jobs) -> Self {
        Self {
            keys: Keys {
                credentials,
                state: Arc::clone(&jobs.state),
                clock: Arc::clone(&jobs.clock),
            },
            sealing: OnceCell::new(),
            opening: Mutex::default(),
            editing: tokio::sync::Mutex::default(),
        }
    }

    pub async fn seal(
        &self,
        job: &JobRecord,
        revision: u32,
        context: &RequestContext,
    ) -> Result<SealedContext, AppError> {
        let (key, cipher) = self.sealing.get_or_try_init(|| self.keys.for_sealing()).await?;
        Ok(Header::current(*key, revision).seal(cipher, job, context))
    }

    pub async fn open(&self, job: &JobRecord, sealed: &SealedContext) -> Result<Opened, AdapterFailure> {
        let (header, ciphertext) = Header::split(&sealed.ciphertext).map_err(|unknown| match unknown {
            Unknown::Damaged => unreadable("it is damaged"),
            Unknown::Newer => unreadable("a newer Bitwire saved it"),
            Unknown::Older => unreadable("an unreleased Bitwire saved it in an older format"),
        })?;
        if header.revision != job.source.context_revision {
            return Err(unreadable("it is not the job's current one"));
        }
        let cipher = self.cipher_for(header.key).await?;
        let nonce =
            XNonce::try_from(sealed.nonce.as_slice()).map_err(|_| unreadable("its nonce is damaged"))?;
        let aad = header.aad(job.id);
        let payload = Payload {
            msg: ciphertext,
            aad: &aad,
        };
        let plain = cipher
            .decrypt(&nonce, payload)
            .map(Zeroizing::new)
            .map_err(|_| unreadable("the key does not open it"))?;
        let plain: Plain = serde_json::from_slice(&plain).map_err(|_| unreadable("it is damaged"))?;
        let context = plain.into_context().ok_or_else(|| unreadable("it is damaged"))?;
        let seal =
            |rest: &RequestContext, revision| Header::current(header.key, revision).seal(&cipher, job, rest);
        Ok(Opened::from_row(job, context, seal))
    }

    /// A delete that fails leaves the key for the next start.
    pub async fn settle_pending(&self) -> Result<(), AppError> {
        match self.keys.settle_pending().await {
            Err(AppError::Credentials(_)) => Ok(()),
            settled => settled,
        }
    }

    async fn cipher_for(&self, id: KeyId) -> Result<XChaCha20Poly1305, AdapterFailure> {
        if let Some(cipher) = self.opening.lock().expect("keys lock").get(&id) {
            return Ok(cipher.clone());
        }
        let cipher = self.keys.for_opening(id).await?;
        self.opening.lock().expect("keys lock").insert(id, cipher.clone());
        Ok(cipher)
    }
}

/// A row sealed before rows kept an origin opens without its secrets, so
/// they are never sent, and is sealed again with what is left.
pub(crate) struct Opened {
    pub context: RequestContext,
    pub erase: Option<(u32, StateWrite)>,
}

impl Opened {
    fn from_row(
        job: &JobRecord,
        context: RequestContext,
        seal: impl FnOnce(&RequestContext, u32) -> SealedContext,
    ) -> Self {
        let is_unbound = context.origin.is_none() && context.holds_secrets();
        let revision = job.source.context_revision.checked_add(1).filter(|_| is_unbound);
        let Some(revision) = revision else {
            return Self { context, erase: None };
        };
        let rest = context.without_secrets();
        let write = if rest.is_empty() {
            StateWrite::DeleteRequestContext(job.id)
        } else {
            let sealed = seal(&rest, revision);
            StateWrite::PutRequestContext { job: job.id, sealed }
        };
        Self {
            context: rest,
            erase: Some((revision, write)),
        }
    }
}

impl Header {
    fn seal(self, cipher: &XChaCha20Poly1305, job: &JobRecord, context: &RequestContext) -> SealedContext {
        let plain = plain::to_json(&context.clone().bound_to(&job.source.input));
        let nonce = XNonce::generate();
        let aad = self.aad(job.id);
        let payload = Payload {
            msg: &plain,
            aad: &aad,
        };
        let sealed = cipher
            .encrypt(&nonce, payload)
            .expect("a context is far below the cipher's limit");
        let mut ciphertext = self.to_bytes().to_vec();
        ciphertext.extend_from_slice(&sealed);
        SealedContext {
            nonce: nonce.to_vec(),
            ciphertext,
        }
    }
}

/// The job can be retried once the credential store is unlocked.
fn unavailable(error: &CredentialError) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        format!("the credential store could not be reached: {}", error.message),
    )
    .with_detail(FailureDetail::CredentialsUnavailable)
}

fn unreadable(reason: &str) -> AdapterFailure {
    AdapterFailure::new(
        JobErrorKind::Storage,
        Retry::Fatal,
        format!("the saved request context cannot be read: {reason}"),
    )
    .with_detail(FailureDetail::CredentialsUnreadable)
}

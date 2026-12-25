//! Every credential-store call bounded in time (A-105): a store that does
//! not answer within [`STORE_DEADLINE`] on the engine's clock fails the
//! call as unavailable, so nothing waits on a keychain prompt no one
//! answers. The call itself runs on the store's own thread and is left to
//! end there.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ports::{ClockPort, CredentialError, CredentialPort};
use bw_core::request::{CredentialRef, Secret};

/// How long a credential-store call may take.
pub(crate) const STORE_DEADLINE: Duration = Duration::from_secs(10);

/// `inner`, each call failing once [`STORE_DEADLINE`] passes on `clock`.
pub(crate) struct Bounded {
    pub inner: Arc<dyn CredentialPort>,
    pub clock: Arc<dyn ClockPort>,
}

impl Bounded {
    pub fn around(inner: Arc<dyn CredentialPort>, clock: &Arc<dyn ClockPort>) -> Arc<dyn CredentialPort> {
        Arc::new(Self {
            inner,
            clock: Arc::clone(clock),
        })
    }

    async fn within<T>(
        &self,
        reference: &CredentialRef,
        call: impl Future<Output = Result<T, CredentialError>>,
    ) -> Result<T, CredentialError> {
        tokio::select! {
            biased;
            answer = call => answer,
            () = self.clock.sleep(STORE_DEADLINE) => {
                Err(CredentialError::new(reference, "the credential store did not answer in time"))
            }
        }
    }
}

#[async_trait]
impl CredentialPort for Bounded {
    async fn fetch(&self, reference: &CredentialRef) -> Result<Option<Secret>, CredentialError> {
        self.within(reference, self.inner.fetch(reference)).await
    }

    async fn create(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.within(reference, self.inner.create(reference, secret)).await
    }

    async fn replace(&self, reference: &CredentialRef, secret: &Secret) -> Result<(), CredentialError> {
        self.within(reference, self.inner.replace(reference, secret))
            .await
    }

    async fn delete(&self, reference: &CredentialRef) -> Result<(), CredentialError> {
        self.within(reference, self.inner.delete(reference)).await
    }
}

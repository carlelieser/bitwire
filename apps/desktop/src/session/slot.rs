//! The one session every window shares, as its calls use it: each takes the
//! session's client and waits for its reply without holding the session.

use std::sync::Arc;

use bw_rpc_client::{Client, ClientError};
use serde_json::Value;
use tokio::sync::{Mutex, MutexGuard};

use crate::call_failure::CallFailure;

/// A session whose calls go to one client it shares.
pub trait OnClient {
    fn client(&self) -> &Arc<Client>;
}

/// The open session, or none.
pub struct Slot<S> {
    session: Mutex<Option<S>>,
}

impl<S> Default for Slot<S> {
    fn default() -> Self {
        Self {
            session: Mutex::new(None),
        }
    }
}

impl<S: OnClient> Slot<S> {
    pub async fn lock(&self) -> MutexGuard<'_, Option<S>> {
        self.session.lock().await
    }

    /// Calls `method` on the open session's client, holding the session
    /// only to take the client, so a slow call holds up no other. When the
    /// connection broke, `ended` is given the session, under the lock,
    /// unless another replaced it while the call waited.
    pub async fn call(
        &self,
        method: &str,
        params: Value,
        ended: impl FnOnce(S),
    ) -> Result<Value, CallFailure> {
        let client = {
            let session = self.session.lock().await;
            let open = session.as_ref().ok_or(CallFailure::NotConnected)?;
            Arc::clone(open.client())
        };
        let called = client.call(method, params).await;
        if let Err(ClientError::Io(_)) = &called {
            let mut session = self.session.lock().await;
            let is_same = session
                .as_ref()
                .is_some_and(|open| Arc::ptr_eq(open.client(), &client));
            if let Some(broken) = session.take_if(|_| is_same) {
                ended(broken);
            }
        }
        Ok(called?)
    }
}

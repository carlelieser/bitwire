//! The one session every window shares, as its calls use it: each takes the
//! session's client and waits for its reply without holding the session.
//!
//! Each start attempt is the next generation, from 1, and a session opened
//! by it keeps its number. A call keeps the
//! generation it was sent on, and a newer session is told to no one before
//! every call sent on an older one has failed (ARCHITECTURE §10.1).

use std::io;
use std::ops::Deref;
use std::sync::Arc;

use bw_rpc_client::{Client, ClientError};
use serde_json::Value;
use tokio::sync::{Mutex, MutexGuard, watch};

use crate::call_failure::{CallFailure, Rejection};

/// A session whose calls go to one client it shares.
pub trait OnClient {
    fn client(&self) -> &Arc<Client>;
}

/// The open session, or none, and the generation of the last one opened.
pub struct Slot<S> {
    session: Mutex<Option<S>>,
    /// 0 until the first session opens. Each call out holds a receiver,
    /// which it drops when it returns.
    generation: watch::Sender<u64>,
}

impl<S> Default for Slot<S> {
    fn default() -> Self {
        Self {
            session: Mutex::new(None),
            generation: watch::Sender::new(0),
        }
    }
}

/// The slot, held: no call takes the session's client until it is let go.
pub struct Held<'a, S> {
    session: MutexGuard<'a, Option<S>>,
    generation: &'a watch::Sender<u64>,
}

impl<S> Deref for Held<'_, S> {
    type Target = Option<S>;

    fn deref(&self) -> &Option<S> {
        &self.session
    }
}

impl<S> Held<'_, S> {
    pub fn take(&mut self) -> Option<S> {
        self.session.take()
    }

    /// The open session, to change what it holds; a new one comes only
    /// through [`Held::open`].
    pub fn open_mut(&mut self) -> Option<&mut S> {
        self.session.as_mut()
    }

    /// Numbers a start attempt, whether it fails or opens a session: the
    /// next generation, which a call sent on an older one fails on (#656).
    pub fn attempt(&mut self) {
        self.generation.send_modify(|generation| *generation += 1);
    }

    /// Puts `session` in the slot as the generation of the attempt just
    /// made, once every call sent on an older one has failed, then has
    /// `announce` tell of it.
    pub async fn open<T>(&mut self, session: S, announce: impl FnOnce(u64) -> T) -> T {
        let generation = *self.generation.borrow();
        self.generation.closed().await;
        *self.session = Some(session);
        announce(generation)
    }
}

/// The client a call was sent with, and the generation it was sent on.
struct Sent {
    client: Arc<Client>,
    generation: u64,
    newer: watch::Receiver<u64>,
}

/// Ready once a session newer than `generation` has opened.
async fn superseded(newer: &mut watch::Receiver<u64>, generation: u64) {
    drop(newer.wait_for(|current| *current != generation).await);
}

impl Sent {
    /// The call's reply; a failure as its connection closed once a newer session opens.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        let Self {
            client,
            generation,
            newer,
        } = self;
        tokio::select! {
            biased;
            called = client.call(method, params) => called,
            () = superseded(newer, *generation) => Err(ClientError::Io(io::ErrorKind::ConnectionAborted.into())),
        }
    }

    fn rejection(&self, failure: CallFailure) -> Rejection {
        Rejection {
            failure,
            generation: self.generation,
        }
    }
}

impl<S: OnClient> Slot<S> {
    pub async fn lock(&self) -> Held<'_, S> {
        Held {
            session: self.session.lock().await,
            generation: &self.generation,
        }
    }

    /// The generation of the last start attempt; 0 before the first.
    pub fn generation(&self) -> u64 {
        *self.generation.borrow()
    }

    /// Calls `method` on the open session's client, holding the session
    /// only to take the client, so a slow call holds up no other. When the
    /// connection broke, or its reader ended on a bad frame, `ended` is
    /// given the session, and waited for under the lock, unless another
    /// replaced it while the call waited. A call still waiting when a newer
    /// session opens fails as its connection closed.
    pub async fn call<E: Future<Output = ()>>(
        &self,
        method: &str,
        params: Value,
        ended: impl FnOnce(S) -> E,
    ) -> Result<Value, Rejection> {
        let mut sent = self.send_with().await?;
        let called = sent.call(method, params).await;
        let has_closed = match &called {
            Ok(_) => false,
            Err(ClientError::Io(_) | ClientError::NotSent(_)) => true,
            Err(_) => sent.client.is_closed(),
        };
        if has_closed {
            self.end(&mut sent, ended).await;
        }
        called.map_err(|error| sent.rejection(error.into()))
    }

    async fn send_with(&self) -> Result<Sent, Rejection> {
        let session = self.session.lock().await;
        // Only once locked: an opening waits for every subscriber, so a call
        // made while a session opens must wait for it, then go on it.
        let newer = self.generation.subscribe();
        let generation = *newer.borrow();
        let Some(open) = session.as_ref() else {
            return Err(Rejection {
                failure: CallFailure::NotConnected,
                generation,
            });
        };
        Ok(Sent {
            client: Arc::clone(open.client()),
            generation,
            newer,
        })
    }

    /// Ends the call's own session, unless a newer one opens first: that
    /// one's opening waits for this call, so this call must not wait for it.
    async fn end<E: Future<Output = ()>>(&self, sent: &mut Sent, ended: impl FnOnce(S) -> E) {
        let Sent {
            client,
            generation,
            newer,
        } = sent;
        tokio::select! {
            mut session = self.session.lock() => {
                let is_same = session.as_ref().is_some_and(|open| Arc::ptr_eq(open.client(), client));
                if let Some(broken) = session.take_if(|_| is_same) {
                    ended(broken).await;
                }
            }
            () = superseded(newer, *generation) => {}
        }
    }
}

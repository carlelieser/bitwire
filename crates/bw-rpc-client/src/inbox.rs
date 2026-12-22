//! Reads the connection on a task of its own and hands each reply to the
//! call waiting for its id, and each notification to the queue, so calls
//! made at once do not wait for each other's replies.

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use bw_core::api::{Id, Request, Response, frame_len};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, ReadHalf};
use tokio::sync::{mpsc, oneshot};

use crate::{ClientError, Stream};

type Reply = oneshot::Sender<Result<Response, ClientError>>;

/// Where a call's reply arrives.
pub(crate) type Answer = oneshot::Receiver<Result<Response, ClientError>>;

/// The calls waiting for a reply, and why the connection closed once it has.
#[derive(Default)]
pub(crate) struct Inbox {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// By request id: the client numbers its requests.
    waiting: HashMap<i64, Reply>,
    closed: Option<Closed>,
}

/// Why the connection ended, kept so every later call is told the same.
#[derive(Clone)]
enum Closed {
    Io(io::ErrorKind, String),
    Protocol(String),
}

impl Closed {
    fn error(&self) -> ClientError {
        match self {
            Self::Io(kind, message) => ClientError::Io(io::Error::new(*kind, message.clone())),
            Self::Protocol(message) => ClientError::Protocol(message.clone()),
        }
    }
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Where the reply to `id` will arrive; the reason instead once closed.
    pub(crate) fn expect(&self, id: i64) -> Result<Answer, ClientError> {
        let mut state = self.lock();
        if let Some(closed) = &state.closed {
            return Err(closed.error());
        }
        let (reply, receiver) = oneshot::channel();
        state.waiting.insert(id, reply);
        Ok(receiver)
    }

    /// Stops waiting for `id`, as when its request could not be sent.
    pub(crate) fn forget(&self, id: i64) {
        self.lock().waiting.remove(&id);
    }

    /// Why the connection closed, for a caller that found it so.
    pub(crate) fn why_closed(&self) -> ClientError {
        self.lock().closed.as_ref().map_or_else(gone, Closed::error)
    }

    fn deliver(&self, response: Response) -> Result<(), Closed> {
        let waiting = match response.id {
            Some(Id::Number(id)) => self.lock().waiting.remove(&id),
            _ => None,
        };
        let Some(reply) = waiting else {
            return Err(Closed::Protocol(format!("unexpected reply to {:?}", response.id)));
        };
        drop(reply.send(Ok(response)));
        Ok(())
    }

    /// Tells every waiting call, and every later one, why it ended.
    fn close(&self, closed: Closed) {
        let mut state = self.lock();
        for (_, reply) in state.waiting.drain() {
            drop(reply.send(Err(closed.error())));
        }
        state.closed = Some(closed);
    }
}

/// The error for a call whose connection ended without a reason.
pub(crate) fn gone() -> ClientError {
    ClientError::Io(io::Error::new(
        io::ErrorKind::BrokenPipe,
        "the engine closed the connection",
    ))
}

/// Reads until the connection ends, then closes the inbox with the reason.
pub(crate) async fn read_all(
    mut reader: ReadHalf<Box<dyn Stream>>,
    inbox: Arc<Inbox>,
    notified: mpsc::UnboundedSender<Request>,
) {
    let closed = loop {
        let delivered = match receive(&mut reader).await {
            Ok(Incoming::Response(response)) => inbox.deliver(response),
            Ok(Incoming::Notification(notification)) => {
                drop(notified.send(notification));
                Ok(())
            }
            Err(closed) => Err(closed),
        };
        if let Err(closed) = delivered {
            break closed;
        }
    };
    inbox.close(closed);
}

/// A message from the engine: a response or a notification.
enum Incoming {
    Response(Response),
    Notification(Request),
}

async fn receive(reader: &mut (impl AsyncRead + Unpin)) -> Result<Incoming, Closed> {
    let io = |error: io::Error| Closed::Io(error.kind(), error.to_string());
    let protocol = |error: &dyn std::fmt::Display| Closed::Protocol(error.to_string());
    let mut header = [0; 4];
    reader.read_exact(&mut header).await.map_err(io)?;
    let len = frame_len(header).map_err(|error| protocol(&error))?;
    let mut body = vec![0; len];
    reader.read_exact(&mut body).await.map_err(io)?;
    let message: Value = serde_json::from_slice(&body).map_err(|error| protocol(&error))?;
    let incoming = if message.get("method").is_some() {
        serde_json::from_value(message).map(Incoming::Notification)
    } else {
        serde_json::from_value(message).map(Incoming::Response)
    };
    incoming.map_err(|error| protocol(&error))
}

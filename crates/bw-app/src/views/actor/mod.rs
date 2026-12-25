//! The actor that keeps one client's view current (ADR-0013, ARCHITECTURE
//! §9.4): it applies the engine's events to its [`View`] by reading each
//! job touched as it is now, serves the view's requests, and writes its
//! replies and changes through one [`ViewSink`], in one order.

mod commands;
mod failing;
mod flush;
mod ports;
mod reads;
mod run;
mod send;
mod turn;

use std::sync::Arc;

use async_trait::async_trait;
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord};
use tokio::sync::{broadcast, mpsc, oneshot};

pub use self::ports::{Readings, ViewPorts};
pub use self::turn::Rebuilds;
use super::change::Op;
use super::key::ViewQuery;
use super::selection::{PageLimit, SelectOp, SelectedPage, StaleCursor, Target, Totals};
use crate::AppError;

/// How many requests wait for a view's actor; one more is refused.
const REQUESTS: usize = 16;

/// Where a view's replies and changes go: the client's connection.
#[async_trait]
pub trait ViewSink: Send + Sync {
    /// Sends `message` now, or gives it back when the connection's queue
    /// is full.
    fn try_send(&self, message: ViewOutbound) -> Result<(), Refused>;

    /// Returns once [`try_send`](Self::try_send) has room, or the
    /// connection is gone.
    async fn ready(&self);
}

/// Why a [`ViewSink`] did not send.
#[derive(Debug)]
pub enum Refused {
    Full(Box<ViewOutbound>),
    /// The client is gone; the view ends.
    Closed,
}

/// What a view's actor writes, in the order it writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewOutbound {
    /// `view.changed`.
    Changed(Changed),
    /// `view.reset`.
    Reset(Snapshot),
    Reply {
        request: u64,
        reply: ViewReply,
    },
}

/// `view.changed`: `ops` turn version `base` into `version`. `jobs` are
/// the rows that entered the window and those in it that changed;
/// `selection` is there when the totals changed since last told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub base: u64,
    pub version: u64,
    pub total: usize,
    pub outside_count: usize,
    pub ops: Vec<Op>,
    pub jobs: Vec<JobRecord>,
    pub selection: Option<Totals>,
}

/// The view whole at `version`: the window's rows and their jobs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub version: u64,
    pub total: usize,
    pub outside_count: usize,
    pub offset: usize,
    pub ids: Vec<JobId>,
    pub jobs: Vec<JobRecord>,
    pub selection: Totals,
}

/// A request to a view's actor, answered by a [`ViewOutbound::Reply`]
/// carrying `id`.
#[derive(Clone, Debug)]
pub struct ViewRequest {
    pub id: u64,
    pub op: ViewOp,
}

#[derive(Clone, Debug)]
pub enum ViewOp {
    Window { offset: usize, count: usize },
    Update(ViewQuery),
    Select { op: SelectOp, target: Target },
    Selected { after: Option<JobId>, limit: PageLimit },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewReply {
    Opened(Snapshot),
    /// The window moved: its rows, and the jobs of those it did not show.
    Window {
        version: u64,
        total: usize,
        outside_count: usize,
        offset: usize,
        ids: Vec<JobId>,
        jobs: Vec<JobRecord>,
    },
    Updated {
        version: u64,
    },
    Selected {
        version: u64,
        selection: Totals,
    },
    Page(Result<SelectedPage, StaleCursor>),
    /// The store could not be read; the view is as it was, except that a
    /// window moved, and a reset over it follows.
    Failed(AppError),
}

/// How a view opens: the request it answers, its query and its window.
#[derive(Clone, Debug)]
pub struct Opening {
    pub request: u64,
    pub query: ViewQuery,
    pub offset: usize,
    pub count: usize,
}

/// The client a view serves: the events it was subscribed to before the
/// view opened, and where its messages go.
pub struct Subscriber {
    pub events: broadcast::Receiver<DomainEvent>,
    pub sink: Arc<dyn ViewSink>,
}

/// A request that did not reach the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsent {
    /// [`REQUESTS`] already wait.
    Busy,
    /// The view has ended: its client went, or its actor panicked.
    Ended,
}

/// Sends a view's requests to its actor, which ends once this is dropped:
/// closing a view is dropping its handle, which the actor sees before
/// anything else, even while its client's queue is full or it waits its
/// turn to read whole. It sends nothing after, serves none of the requests
/// still queued, and drops what it held for the client.
#[derive(Clone, Debug)]
pub struct ViewHandle {
    requests: mpsc::Sender<ViewRequest>,
    /// Dropped with the last handle, which the actor waits on.
    _open: Arc<oneshot::Sender<()>>,
}

impl ViewHandle {
    pub fn send(&self, request: ViewRequest) -> Result<(), Unsent> {
        self.requests.try_send(request).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => Unsent::Busy,
            mpsc::error::TrySendError::Closed(_) => Unsent::Ended,
        })
    }
}

/// The line logged when a view's actor panics; it names nothing of the
/// view.
const PANICKED: &str = "a list view ended: its actor panicked";

/// Starts the actor of a view of `opening`'s query, which reads its
/// members, then answers the opening request through `subscriber`'s sink.
/// An actor that panics ends its view, as [`Unsent::Ended`] then tells,
/// and logs [`PANICKED`] once.
pub fn open(ports: ViewPorts, opening: Opening, subscriber: Subscriber) -> ViewHandle {
    let (requests, received) = mpsc::channel(REQUESTS);
    let (open, closing) = oneshot::channel();
    let warnings = ports.warnings.clone();
    let actor = tokio::spawn(run::Actor::start(ports, opening, (subscriber, received, closing)));
    tokio::spawn(async move {
        if actor.await.is_err_and(|error| error.is_panic()) {
            drop(warnings.send(PANICKED.to_owned()));
        }
    });
    ViewHandle {
        requests,
        _open: Arc::new(open),
    }
}

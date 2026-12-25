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

const REQUESTS: usize = 16;

#[async_trait]
pub trait ViewSink: Send + Sync {
    fn try_send(&self, message: ViewOutbound) -> Result<(), Refused>;

    async fn ready(&self);
}

#[derive(Debug)]
pub enum Refused {
    Full(Box<ViewOutbound>),
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewOutbound {
    Changed(Changed),
    Reset(Snapshot),
    Reply {
        request: u64,
        reply: ViewReply,
    },
}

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
    Failed(AppError),
}

#[derive(Clone, Debug)]
pub struct Opening {
    pub request: u64,
    pub query: ViewQuery,
    pub offset: usize,
    pub count: usize,
}

pub struct Subscriber {
    pub events: broadcast::Receiver<DomainEvent>,
    pub sink: Arc<dyn ViewSink>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsent {
    Busy,
    Ended,
}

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

/// Names nothing of the view.
const PANICKED: &str = "a list view ended: its actor panicked";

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

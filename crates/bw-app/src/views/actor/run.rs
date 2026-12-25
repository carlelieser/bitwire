//! The actor's state and its loop: what wakes it, and what each wake does.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, DomainEvent, JobRecord};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc, oneshot};

use super::flush::FLUSH;
use super::{Opening, Subscriber, ViewOutbound, ViewPorts, ViewReply, ViewRequest, ViewSink};
use crate::views::view::View;

/// Events taken in a row before the actor sends what is due, so a flood
/// of them holds back no flush. A request still waits for the events
/// before it.
const BATCH: usize = 256;

pub(super) struct Actor {
    pub(super) ports: ViewPorts,
    pub(super) view: View,
    pub(super) events: broadcast::Receiver<DomainEvent>,
    requests: mpsc::Receiver<ViewRequest>,
    /// Ends once the view's last handle is dropped; never waited on again
    /// after, as the actor then ends.
    pub(super) closing: oneshot::Receiver<()>,
    pub(super) sink: Arc<dyn ViewSink>,
    /// The window as the client last asked for it, its offset where it
    /// landed: its offset and count.
    pub(super) window: (usize, usize),
    /// The window's jobs as the client last got them.
    pub(super) shown: HashMap<JobId, JobRecord>,
    /// The jobs events touched that the view has not read since.
    pub(super) touched: HashSet<JobId>,
    /// Events were lost, or a read failed: the next flush reads the view
    /// whole, and sends it as a reset.
    pub(super) is_lagged: bool,
    /// The reads failed in a row.
    pub(super) failures: u32,
    pub(super) flush_at: Option<Instant>,
    /// When news of the totals' bytes alone is sent, held from when it came.
    pub(super) bytes_at: Option<Instant>,
    /// What the sink refused, in order; nothing is sent before it.
    pub(super) refused: VecDeque<ViewOutbound>,
    /// Events taken in a row.
    in_row: usize,
    /// The client is gone.
    pub(super) is_gone: bool,
}

enum Wake {
    Event(Result<DomainEvent, RecvError>),
    Request(Option<ViewRequest>),
    Flush,
    Bytes,
    Ready,
    /// Events wait, and no flush was due.
    Turn,
}

/// What a view's actor takes from the client: its events, and the
/// requests of its handle and the handle's drop.
type Link = (Subscriber, mpsc::Receiver<ViewRequest>, oneshot::Receiver<()>);

impl Actor {
    pub(super) async fn start(ports: ViewPorts, opening: Opening, link: Link) {
        let (Subscriber { events, sink }, requests, closing) = link;
        let mut actor = Self {
            view: View::open(opening.query.clone(), &[]),
            ports,
            events,
            requests,
            closing,
            sink,
            window: (0, 0),
            shown: HashMap::new(),
            touched: HashSet::new(),
            is_lagged: false,
            failures: 0,
            flush_at: None,
            bytes_at: None,
            refused: VecDeque::new(),
            in_row: 0,
            is_gone: false,
        };
        let request = opening.request;
        let reply = match actor.opened(opening).await {
            Ok(Some(snapshot)) => ViewReply::Opened(snapshot),
            Ok(None) => return,
            Err(error) => ViewReply::Failed(error),
        };
        let is_open = matches!(reply, ViewReply::Opened(_));
        actor.send(ViewOutbound::Reply { request, reply });
        if is_open {
            actor.run().await;
        }
    }

    async fn run(&mut self) {
        while !self.is_gone {
            let wake = self.wake().await;
            self.in_row = match wake {
                Wake::Event(Ok(_)) => self.in_row + 1,
                _ => 0,
            };
            match wake {
                Wake::Event(Ok(event)) => self.touch(touched_by(&event)),
                Wake::Event(Err(RecvError::Lagged(_))) => self.lagged(),
                Wake::Event(Err(RecvError::Closed)) | Wake::Request(None) => return,
                Wake::Request(Some(request)) => self.serve(request).await,
                Wake::Flush => self.flush().await,
                Wake::Bytes => self.send_change().await,
                Wake::Ready => self.resend().await,
                Wake::Turn => {}
            }
        }
    }

    async fn wake(&mut self) -> Wake {
        let is_blocked = !self.refused.is_empty();
        let is_flooded = self.in_row >= BATCH;
        let can_serve = !(is_blocked || is_flooded);
        let clock = &*self.ports.clock;
        let flush = until(clock, self.flush_at);
        let bytes = until(clock, self.bytes_at.filter(|_| !is_blocked));
        tokio::select! {
            biased;
            _ = &mut self.closing => Wake::Request(None),
            () = self.sink.ready(), if is_blocked => Wake::Ready,
            event = self.events.recv(), if !is_flooded => Wake::Event(event),
            () = flush => Wake::Flush,
            () = bytes => Wake::Bytes,
            request = self.requests.recv(), if can_serve => Wake::Request(request),
            () = std::future::ready(()), if is_flooded => Wake::Turn,
        }
    }

    /// Whether the client closed the view: its last handle is dropped,
    /// whatever requests it left queued.
    pub(super) fn is_closed(&self) -> bool {
        self.requests.is_closed()
    }

    /// Takes in a job an event touched, for the next flush to read.
    pub(super) fn touch(&mut self, job: Option<JobId>) {
        if let Some(job) = job {
            self.touched.insert(job);
            self.due();
        }
    }

    pub(super) fn lagged(&mut self) {
        self.is_lagged = true;
        self.due();
    }

    /// Makes sure a flush comes, at most [`FLUSH`] from now.
    pub(super) fn due(&mut self) {
        let at = self.ports.clock.now() + FLUSH;
        self.flush_at.get_or_insert(at);
    }
}

/// The job an event is about, when a view may show it otherwise now.
pub(super) fn touched_by(event: &DomainEvent) -> Option<JobId> {
    match event {
        DomainEvent::JobAdded { job, .. }
        | DomainEvent::JobRemoved { job }
        | DomainEvent::JobState { job, .. }
        | DomainEvent::JobProgress { job, .. }
        | DomainEvent::JobUpdated { job, .. } => Some(*job),
        _ => None,
    }
}

/// Completes at `at` on `clock`; never when there is none.
async fn until(clock: &dyn ClockPort, at: Option<Instant>) {
    match at {
        Some(at) => clock.sleep(at.saturating_duration_since(clock.now())).await,
        None => std::future::pending().await,
    }
}

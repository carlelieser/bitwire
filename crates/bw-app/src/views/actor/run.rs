//! The actor's state and its loop: what wakes it, and what each wake does.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, DomainEvent};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc};

use super::flush::FLUSH;
use super::{Opening, Subscriber, ViewOutbound, ViewPorts, ViewReply, ViewRequest, ViewSink};
use crate::views::view::View;

pub(super) struct Actor {
    pub(super) ports: ViewPorts,
    pub(super) view: View,
    pub(super) events: broadcast::Receiver<DomainEvent>,
    requests: mpsc::Receiver<ViewRequest>,
    pub(super) sink: Arc<dyn ViewSink>,
    /// The window as the client last asked for it: its offset and count.
    pub(super) window: (usize, usize),
    /// The jobs events touched that the view has not read since.
    pub(super) touched: HashSet<JobId>,
    /// Events were lost, or a read failed: the next flush reads the view
    /// whole, and sends it as a reset.
    pub(super) is_lagged: bool,
    pub(super) flush_at: Option<Instant>,
    /// When news of the totals' bytes alone is sent, held from when it came.
    pub(super) bytes_at: Option<Instant>,
    /// What the sink refused, in order; nothing is sent before it.
    pub(super) refused: VecDeque<ViewOutbound>,
    /// The client is gone.
    pub(super) is_gone: bool,
}

enum Wake {
    Event(Result<DomainEvent, RecvError>),
    Request(Option<ViewRequest>),
    Flush,
    Bytes,
    Ready,
}

impl Actor {
    pub(super) async fn start(
        ports: ViewPorts,
        opening: Opening,
        link: (Subscriber, mpsc::Receiver<ViewRequest>),
    ) {
        let (Subscriber { events, sink }, requests) = link;
        let mut actor = Self {
            view: View::open(opening.query.clone(), &[]),
            ports,
            events,
            requests,
            sink,
            window: (0, 0),
            touched: HashSet::new(),
            is_lagged: false,
            flush_at: None,
            bytes_at: None,
            refused: VecDeque::new(),
            is_gone: false,
        };
        let request = opening.request;
        let reply = match actor.opened(opening).await {
            Ok(snapshot) => ViewReply::Opened(snapshot),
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
            match self.wake().await {
                Wake::Event(Ok(event)) => self.touch(touched_by(&event)),
                Wake::Event(Err(RecvError::Lagged(_))) => self.lagged(),
                Wake::Event(Err(RecvError::Closed)) | Wake::Request(None) => return,
                Wake::Request(Some(request)) => self.serve(request).await,
                Wake::Flush => self.flush().await,
                Wake::Bytes => self.send_change().await,
                Wake::Ready => self.resend().await,
            }
        }
    }

    async fn wake(&mut self) -> Wake {
        let is_blocked = !self.refused.is_empty();
        let clock = &*self.ports.clock;
        let flush = until(clock, self.flush_at);
        let bytes = until(clock, self.bytes_at.filter(|_| !is_blocked));
        tokio::select! {
            biased;
            () = self.sink.ready(), if is_blocked => Wake::Ready,
            event = self.events.recv() => Wake::Event(event),
            () = flush => Wake::Flush,
            () = bytes => Wake::Bytes,
            request = self.requests.recv(), if !is_blocked => Wake::Request(request),
        }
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

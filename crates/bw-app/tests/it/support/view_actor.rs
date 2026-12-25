//! A view's actor over a memory store, on a manual clock: events the test
//! sends, and a sink the test reads, which holds only as many messages as
//! the test lets it.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bw_app::views::{
    Opening, Reading, Readings, Refused, Snapshot, Subscriber, ViewHandle, ViewOp, ViewOutbound, ViewPorts,
    ViewQuery, ViewReply, ViewRequest, ViewSink, open,
};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState};
use tokio::sync::{broadcast, mpsc};

use super::gated_state::GatedState;
use super::{idle, within};

/// How often the actor sends changes.
pub const FLUSH: Duration = Duration::from_millis(100);

/// How a view starts: its jobs, query and window, and its readings.
pub struct Setup {
    pub jobs: Vec<JobRecord>,
    pub query: ViewQuery,
    pub window: (usize, usize),
    pub readings: HashMap<JobId, Reading>,
    /// How many messages the sink holds unread.
    pub room: usize,
    /// How many events wait for the actor before it loses some.
    pub backlog: usize,
}

impl Setup {
    pub fn new(jobs: Vec<JobRecord>, query: ViewQuery, window: (usize, usize)) -> Self {
        Self {
            jobs,
            query,
            window,
            readings: HashMap::new(),
            room: 64,
            backlog: 8_192,
        }
    }
}

/// An open view and what the test drives it by.
pub struct Viewed {
    pub state: Arc<GatedState>,
    pub clock: Arc<ManualClock>,
    pub events: broadcast::Sender<DomainEvent>,
    pub handle: ViewHandle,
    pub sent: mpsc::Receiver<ViewOutbound>,
}

/// Opens the view `setup` describes, its opening reply left unread.
pub async fn start(setup: Setup) -> Viewed {
    let memory = Arc::new(MemoryState::default());
    let queue = setup.jobs.first().map(|job| job.queue).expect("a job");
    let mut writes = vec![StateWrite::PutQueue(queue_record(queue))];
    writes.extend(setup.jobs.into_iter().map(StateWrite::put_job));
    memory.commit(writes).await.expect("the jobs are stored");
    let state = Arc::new(GatedState::new(memory));
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let (events, subscribed) = broadcast::channel(setup.backlog);
    let (sender, sent) = mpsc::channel(setup.room);
    let ports = ViewPorts {
        state: Arc::clone(&state) as Arc<dyn StatePort>,
        clock: Arc::clone(&clock) as _,
        readings: Arc::new(Fixed(setup.readings)),
    };
    let opening = Opening {
        request: 0,
        query: setup.query,
        offset: setup.window.0,
        count: setup.window.1,
    };
    let subscriber = Subscriber {
        events: subscribed,
        sink: Arc::new(Sink(sender)),
    };
    let handle = open(ports, opening, subscriber);
    idle().await;
    Viewed {
        state,
        clock,
        events,
        handle,
        sent,
    }
}

impl Viewed {
    /// The opening reply.
    pub async fn opened(&mut self) -> Snapshot {
        match self.recv().await {
            ViewOutbound::Reply {
                request: 0,
                reply: ViewReply::Opened(snapshot),
            } => snapshot,
            other => panic!("not the opening reply: {other:?}"),
        }
    }

    /// The next message the actor sent, within paused time's patience.
    pub async fn recv(&mut self) -> ViewOutbound {
        let sent = within(self.sent.recv()).await.expect("a message within patience");
        sent.expect("the view goes on")
    }

    /// Every message sent and not read yet.
    pub fn drain(&mut self) -> Vec<ViewOutbound> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }

    /// Stores `job` as it is now and says it changed.
    pub async fn change(&self, job: JobRecord) {
        let id = job.id;
        self.put(vec![job]).await;
        self.tell(DomainEvent::JobUpdated {
            job: id,
            has_moved: false,
        });
    }

    pub async fn put(&self, jobs: Vec<JobRecord>) {
        let writes = jobs.into_iter().map(StateWrite::put_job).collect();
        self.state
            .inner
            .commit(writes)
            .await
            .expect("the jobs are stored");
    }

    pub fn tell(&self, event: DomainEvent) {
        self.events.send(event).expect("the view listens");
    }

    /// Sends request `id` and lets the actor answer it.
    pub async fn ask(&self, id: u64, op: ViewOp) {
        self.handle
            .send(ViewRequest { id, op })
            .expect("the request is taken");
        idle().await;
    }

    /// Moves the clock on by `by`, then lets the actor do what it would.
    pub async fn tick(&self, by: Duration) {
        idle().await;
        self.clock.advance(by);
        idle().await;
    }
}

/// The reply to request `id`.
pub fn reply_to(message: ViewOutbound, id: u64) -> ViewReply {
    match message {
        ViewOutbound::Reply { request, reply } if request == id => reply,
        other => panic!("not the reply to {id}: {other:?}"),
    }
}

fn queue_record(id: bw_core::ids::QueueId) -> QueueRecord {
    QueueRecord {
        id,
        name: "Views".to_owned(),
        max_active: 1,
        directory: None,
        is_paused: false,
        position: 0,
        download_limit: None,
    }
}

/// Readings that stay as the test set them.
struct Fixed(HashMap<JobId, Reading>);

impl Readings for Fixed {
    fn reading(&self, job: JobId) -> Reading {
        self.0.get(&job).copied().unwrap_or_default()
    }
}

/// A connection's bounded queue, read by the test.
struct Sink(mpsc::Sender<ViewOutbound>);

#[async_trait]
impl ViewSink for Sink {
    fn try_send(&self, message: ViewOutbound) -> Result<(), Refused> {
        self.0.try_send(message).map_err(|error| match error {
            mpsc::error::TrySendError::Full(message) => Refused::Full(Box::new(message)),
            mpsc::error::TrySendError::Closed(_) => Refused::Closed,
        })
    }

    async fn ready(&self) {
        drop(self.0.reserve().await);
    }
}

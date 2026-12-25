//! A view's actor over a memory store, on a manual clock: events the test
//! sends, and a sink the test reads, which holds only as many messages as
//! the test lets it.

mod fakes;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bw_app::views::{
    Opening, Reading, Readings, Snapshot, Subscriber, ViewHandle, ViewOp, ViewOutbound, ViewPorts, ViewQuery,
    ViewReply, ViewRequest, open,
};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState};
use tokio::sync::{broadcast, mpsc};

use self::fakes::{Even, Fixed, Panicking, Sink};
use super::gated_state::GatedState;
use super::view_jobs::job;
use super::{Fixture, GatedProtocol, idle, within};

/// How often the actor sends changes.
pub const FLUSH: Duration = Duration::from_millis(100);

/// How a view starts: its jobs, query and window, and its readings.
pub struct Setup {
    pub jobs: Vec<JobRecord>,
    pub query: ViewQuery,
    pub window: (usize, usize),
    /// The jobs measured; the others have no reading.
    pub readings: HashMap<JobId, Reading>,
    /// How many messages the sink holds unread.
    pub room: usize,
    /// How many events wait for the actor before it loses some.
    pub backlog: usize,
    /// What every draw of randomness gives.
    pub fraction: f64,
    /// Readings that panic, as a broken invariant would.
    pub is_panicking: bool,
    /// The read of the query's jobs in order, counted from 1, that waits
    /// for the store's release.
    pub held_read: Option<usize>,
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
            fraction: 0.0,
            is_panicking: false,
            held_read: None,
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
    /// The log lines written since the view opened.
    pub warnings: broadcast::Receiver<String>,
    ports: ViewPorts,
}

/// Opens the view `setup` describes, its opening reply left unread.
pub async fn start(setup: Setup) -> Viewed {
    let memory = Arc::new(MemoryState::default());
    let queue = setup.jobs.first().map(|job| job.queue).expect("a job");
    let mut writes = vec![StateWrite::PutQueue(queue_record(queue))];
    writes.extend(setup.jobs.into_iter().map(StateWrite::put_job));
    memory.commit(writes).await.expect("the jobs are stored");
    let state = Arc::new(GatedState::new(memory));
    if let Some(nth) = setup.held_read {
        state.hold_member_read(nth);
    }
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let (events, _) = broadcast::channel(setup.backlog);
    let readings: Arc<dyn Readings> = match setup.is_panicking {
        true => Arc::new(Panicking),
        false => Arc::new(Fixed(setup.readings)),
    };
    let ports = ViewPorts {
        state: Arc::clone(&state) as Arc<dyn StatePort>,
        clock: Arc::clone(&clock) as _,
        random: Arc::new(Even(setup.fraction)),
        warnings: broadcast::channel(16).0,
        ..engine_ports(readings).await
    };
    let shared = Shared {
        state,
        clock,
        events,
        ports,
    };
    shared.open(setup.query, setup.window, setup.room).await
}

/// The ports an engine of its own gives a view, its turns to read whole
/// among them, which only an engine makes.
async fn engine_ports(readings: Arc<dyn Readings>) -> ViewPorts {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.view_ports(readings)
}

/// What the views a test opens share.
#[derive(Clone)]
struct Shared {
    state: Arc<GatedState>,
    clock: Arc<ManualClock>,
    events: broadcast::Sender<DomainEvent>,
    ports: ViewPorts,
}

impl Shared {
    async fn open(self, query: ViewQuery, window: (usize, usize), room: usize) -> Viewed {
        let (sender, sent) = mpsc::channel(room);
        let opening = Opening {
            request: 0,
            query,
            offset: window.0,
            count: window.1,
        };
        let subscriber = Subscriber {
            events: self.events.subscribe(),
            sink: Arc::new(Sink(sender)),
        };
        let warnings = self.ports.warnings.subscribe();
        let handle = open(self.ports.clone(), opening, subscriber);
        idle().await;
        Viewed {
            state: self.state,
            clock: self.clock,
            events: self.events,
            handle,
            sent,
            warnings,
            ports: self.ports,
        }
    }
}

impl Viewed {
    /// Opens another view of `query` over the same store, clock, events
    /// and turns to read whole, its sink holding `room` messages.
    pub async fn beside(&self, query: ViewQuery, window: (usize, usize), room: usize) -> Self {
        let shared = Shared {
            state: Arc::clone(&self.state),
            clock: Arc::clone(&self.clock),
            events: self.events.clone(),
            ports: self.ports.clone(),
        };
        shared.open(query, window, room).await
    }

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

    /// Every log line written and not read yet.
    pub fn logged(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.warnings.try_recv().ok()).collect()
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

    /// Job `id` as the store holds it now.
    pub async fn stored(&self, id: JobId) -> JobRecord {
        let job = self.state.inner.job(id).await.expect("a read");
        job.expect("a stored job")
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

/// `count` jobs that sort after every other, and their arrivals.
pub fn arrivals(count: u64) -> (Vec<JobRecord>, Vec<DomainEvent>) {
    let jobs: Vec<JobRecord> = (1..=count)
        .map(|number| job(100_000 + number, &format!("z{number:05}")))
        .collect();
    let added = jobs.iter().map(|job| DomainEvent::JobAdded {
        job: job.id,
        queue: job.queue,
    });
    let events = added.collect();
    (jobs, events)
}

/// Each of `jobs` with `completed` bytes done, and the events that say so.
pub fn progressed(jobs: &[JobRecord], completed: u64) -> (Vec<JobRecord>, Vec<DomainEvent>) {
    let changed = jobs.iter().map(|job| JobRecord {
        completed_bytes: completed,
        ..job.clone()
    });
    let updated = jobs.iter().map(|job| DomainEvent::JobUpdated {
        job: job.id,
        has_moved: false,
    });
    (changed.collect(), updated.collect())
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

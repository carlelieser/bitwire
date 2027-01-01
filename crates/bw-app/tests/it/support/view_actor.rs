mod fakes;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bw_app::views::{
    Opening, Reading, Readings, Snapshot, Subscriber, ViewHandle, ViewOp, ViewOutbound, ViewPorts, ViewQuery,
    ViewReply, ViewRequest, open,
};
use bw_core::ids::JobId;
use bw_core::ports::{DomainEvent, JobContent, JobRecord, QueueRecord, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, MemoryState};
use tokio::sync::{broadcast, mpsc};

use self::fakes::{Even, Fixed, Panicking, Sink};
use super::gated_state::GatedState;
use super::view_jobs::job;
use super::{Fixture, GatedProtocol, idle, within};

pub const FLUSH: Duration = Duration::from_millis(100);

pub struct Setup {
    pub jobs: Vec<JobRecord>,
    pub query: ViewQuery,
    pub window: (usize, usize),
    pub readings: HashMap<JobId, Reading>,
    pub room: usize,
    pub backlog: usize,
    pub fraction: f64,
    pub is_panicking: bool,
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

pub struct Viewed {
    pub state: Arc<GatedState>,
    pub clock: Arc<ManualClock>,
    pub events: broadcast::Sender<DomainEvent>,
    pub handle: ViewHandle,
    pub sent: mpsc::Receiver<ViewOutbound>,
    pub warnings: broadcast::Receiver<String>,
    ports: ViewPorts,
}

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

/// Only an engine makes the turns to read whole.
async fn engine_ports(readings: Arc<dyn Readings>) -> ViewPorts {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.view_ports(readings)
}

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
    pub async fn beside(&self, query: ViewQuery, window: (usize, usize), room: usize) -> Self {
        let shared = Shared {
            state: Arc::clone(&self.state),
            clock: Arc::clone(&self.clock),
            events: self.events.clone(),
            ports: self.ports.clone(),
        };
        shared.open(query, window, room).await
    }

    pub async fn opened(&mut self) -> Snapshot {
        match self.recv().await {
            ViewOutbound::Reply {
                request: 0,
                reply: ViewReply::Opened(snapshot),
            } => snapshot,
            other => panic!("not the opening reply: {other:?}"),
        }
    }

    pub async fn recv(&mut self) -> ViewOutbound {
        let sent = within(self.sent.recv()).await.expect("a message within patience");
        sent.expect("the view goes on")
    }

    pub fn drain(&mut self) -> Vec<ViewOutbound> {
        std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
    }

    pub fn logged(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.warnings.try_recv().ok()).collect()
    }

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

    pub async fn stored(&self, id: JobId) -> JobRecord {
        let job = self.state.inner.job(id).await.expect("a read");
        job.expect("a stored job")
    }

    pub fn tell(&self, event: DomainEvent) {
        self.events.send(event).expect("the view listens");
    }

    pub async fn ask(&self, id: u64, op: ViewOp) {
        self.handle
            .send(ViewRequest { id, op })
            .expect("the request is taken");
        idle().await;
    }

    pub async fn tick(&self, by: Duration) {
        idle().await;
        self.clock.advance(by);
        idle().await;
    }
}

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

pub fn progressed(jobs: &[JobRecord], completed: u64) -> (Vec<JobRecord>, Vec<DomainEvent>) {
    let changed = jobs.iter().map(|job| JobRecord {
        content: JobContent {
            completed_bytes: completed,
            ..job.clone().content
        },
        ..job.clone()
    });
    let updated = jobs.iter().map(|job| DomainEvent::JobUpdated {
        job: job.id,
        has_moved: false,
    });
    (changed.collect(), updated.collect())
}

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

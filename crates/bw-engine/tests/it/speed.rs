//! F-2.1 acceptance: against a server that caps each connection at a fixed
//! rate, N connections download at no less than 0.9 × N times that rate, and
//! never more than N requests run at once. The speed is measured between
//! the first and the last tenth of the bytes. Time is paused: the server
//! paces each connection on Tokio's clock, which moves only once every task
//! waits, so the speed is the same on any runner. Bytes go to memory: disk
//! writer threads run outside Tokio, so paused time would pass while they
//! catch up.

use std::sync::Arc;
use std::time::Duration;

use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::DomainEvent;
use bw_runtime::TokioClock;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, RecordingSink};
use bw_testkit::server::{FaultServer, Resource};
use tokio::time::Instant;

const MIB: u64 = 1024 * 1024;
const RATE: u64 = MIB;
const CONNECTIONS: usize = 4;
/// Six seconds at full speed; the measured middle lasts about five.
const SIZE: u64 = 24 * MIB;
fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join("bitwire-speed")
}

/// Longer than the download takes at any speed the test accepts.
const PATIENCE: Duration = Duration::from_secs(60 * 60);

async fn engine(storage: Arc<MemoryStorage>, events: Arc<RecordingSink>) -> Engine {
    let ports = Ports {
        plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: Arc::new(MemoryState::default()),
        storage,
        protocols: vec![Arc::new(
            HttpProtocol::new(Arc::new(TokioClock)).expect("client builds"),
        )],
        clock: Arc::new(TokioClock),
        events,
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
    };
    let settings = Settings {
        connections_per_job: CONNECTIONS,
        min_segment: 512 * 1024,
        checkpoint_interval: Duration::from_millis(20),
        ..Settings::new(folder())
    };
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

/// When the download had stored a byte count, from its progress events.
#[derive(Clone, Copy)]
struct Mark {
    at: Instant,
    written: u64,
}

/// What the job's events since `seen` say: progress marks, and whether it
/// completed.
fn read_events(events: &RecordingSink, id: JobId, seen: &mut usize) -> (Vec<Mark>, bool) {
    let all = events.events();
    let (mut marks, mut is_complete) = (Vec::new(), false);
    for event in &all[*seen..] {
        match event {
            DomainEvent::JobProgress {
                job, completed_bytes, ..
            } if *job == id => marks.push(Mark {
                at: Instant::now(),
                written: *completed_bytes,
            }),
            DomainEvent::JobState { job, current, .. } if *job == id => {
                assert!(!matches!(current, State::Failed(_)), "the download failed");
                is_complete = *current == State::Complete;
            }
            _ => {}
        }
    }
    *seen = all.len();
    (marks, is_complete)
}

/// Follows the job's events until it completes; returns the first marks at
/// which it had stored at least each of `thresholds`.
async fn watch(events: &RecordingSink, id: JobId, thresholds: [u64; 2]) -> [Mark; 2] {
    let mut published = events.published();
    let (mut seen, mut marks) = (0, Vec::new());
    loop {
        published.mark_unchanged();
        let (fresh, is_complete) = read_events(events, id, &mut seen);
        marks.extend(fresh);
        if is_complete {
            break;
        }
        published.changed().await.expect("the sink lives");
    }
    thresholds.map(|threshold| {
        let reached = marks.iter().find(|mark| mark.written >= threshold);
        *reached.expect("progress passed the threshold")
    })
}

#[tokio::test(start_paused = true)]
async fn n_capped_connections_reach_nine_tenths_of_n_times_the_cap() {
    let server = FaultServer::start_on(Arc::new(TokioClock)).await;
    let data: Vec<u8> = (0..SIZE).map(|offset| (offset % 251) as u8).collect();
    server.serve("/data.bin", Resource::new(data.clone()));
    server.limit_rate(Some(RATE));
    let storage = Arc::new(MemoryStorage::default().with_folder(folder()));
    let events = Arc::new(RecordingSink::default());
    let engine = engine(Arc::clone(&storage), Arc::clone(&events)).await;

    let add = AddJob {
        input: Locator::Url(server.url("/data.bin")),
        directory: None,
        queue: None,
    };
    let job = engine.add(add).await.expect("add");
    let marks = watch(&events, job.id, [SIZE / 10, SIZE * 9 / 10]);
    let [first, last] = tokio::time::timeout(PATIENCE, marks)
        .await
        .expect("the download ends");

    let floor = 0.9 * CONNECTIONS as f64 * RATE as f64;
    let window = last.at.duration_since(first.at).as_secs_f64();
    let speed = (last.written - first.written) as f64 / window;
    assert!(
        speed >= floor,
        "{speed:.0} B/s is under 0.9 × {CONNECTIONS} × {RATE} B/s"
    );
    let in_flight = server.connections().peak_in_flight;
    assert!(
        in_flight <= CONNECTIONS as u64,
        "{in_flight} requests ran at once"
    );
    let written = storage.file(&folder().join("data.bin"));
    assert!(written == Some(data), "the file differs from the source");
}

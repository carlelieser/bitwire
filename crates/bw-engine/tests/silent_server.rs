//! A server that goes silent mid-body, end to end over the real HTTP
//! adapter and the default settings: the connection shows as Stalled after
//! 10 s, fails at the 30 s read timeout, and the job resumes from the last
//! byte written to a complete file. A connection whose bytes keep coming
//! inside every interval never stalls, and one that stalls recovers when
//! bytes come again. Time is a manual clock the test moves; the server
//! sends only what its gate lets through, so every check follows a step of
//! the test and never a wait.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, ConnectionStatus, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink, Sleeper};
use bw_testkit::server::{Fault, FaultServer, Gate, Resource};

const PATH: &str = "/data.bin";
const KIB: u64 = 1024;
/// Under two minimum segments, so one connection fetches it all.
const SIZE: u64 = 1024 * KIB;
/// Progress is kept in blocks of this size, and the server sends frames
/// of 1 KiB.
const BLOCK: u64 = 64 * KIB;
const FRAMES_PER_BLOCK: usize = 64;
const HELD_AT: u64 = BLOCK;
const SECOND: Duration = Duration::from_secs(1);
const NANO: Duration = Duration::from_nanos(1);
/// The defaults of `connections.stall_after` and `connections.read_timeout`.
const STALL_AFTER: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

struct Download {
    server: FaultServer,
    clock: Arc<ManualClock>,
    engine: Engine,
    body: Vec<u8>,
    folder: tempfile::TempDir,
}

impl Download {
    /// An engine on the default settings, with checkpoints far apart so
    /// the only one-second timer is the speed sample.
    async fn start(fault: Fault) -> Self {
        let server = FaultServer::start().await;
        let body: Vec<u8> = (0..SIZE).map(|index| (index % 251) as u8).collect();
        server.serve(PATH, Resource::new(body.clone()));
        // The probe takes the first fault; it asks for one byte, before any hold.
        server.inject(PATH, fault.clone());
        server.inject(PATH, fault);
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let folder = tempfile::tempdir().expect("temp dir");
        let ports = Ports {
            state: Arc::new(MemoryState::default()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
            events: Arc::new(RecordingSink::default()),
            net_env: Arc::new(FakeNetEnv::default()),
        };
        let settings = Settings {
            checkpoint_interval: Duration::from_secs(3_600),
            ..Settings::new(folder.path().to_owned())
        };
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            server,
            clock,
            engine,
            body,
            folder,
        }
    }

    async fn add(&self) -> JobId {
        let add = AddJob {
            input: Locator::Url(self.server.url(PATH)),
            directory: None,
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    /// Bytes on disk; the one connection writes them in order from 0.
    async fn written(&self, id: JobId) -> u64 {
        let segments = self.engine.segments(id).await.expect("segments");
        segments
            .complete
            .iter()
            .map(|range| range.end - range.start)
            .sum()
    }

    async fn statuses(&self, id: JobId) -> Vec<ConnectionStatus> {
        let open = self.engine.connections(id).await.expect("connections");
        open.connections
            .iter()
            .map(|connection| connection.status)
            .collect()
    }

    async fn state(&self, id: JobId) -> State {
        self.engine.job(id).await.expect("job").state
    }

    /// Moves the clock to `at` and waits for the speed sample taken there.
    async fn sample_at(&self, at: Duration) {
        self.clock.advance_to(at);
        self.clock
            .sleeping(|sleeper| sleeper.started == at && sleeper.due == at + SECOND)
            .await;
    }

    fn ranges_asked(&self) -> Vec<Option<String>> {
        self.server
            .requests()
            .into_iter()
            .map(|request| request.range)
            .collect()
    }
}

/// Lets the engine and the server run until `condition` holds. Nothing
/// here moves the clock, so how long this takes changes no outcome.
async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    while !condition().await {
        tokio::task::yield_now().await;
    }
}

/// Fails a test that stops making progress instead of hanging it.
async fn guarded(test: impl Future<Output = ()>) {
    tokio::time::timeout(Duration::from_secs(60), test)
        .await
        .expect("the download kept moving");
}

fn is_backoff(sleeper: &Sleeper) -> bool {
    sleeper.started == READ_TIMEOUT && sleeper.due - sleeper.started < SECOND
}

#[tokio::test]
async fn a_silent_server_stalls_then_times_out_and_the_download_resumes() {
    guarded(async {
        let gate = Gate::new();
        let held = Fault::Held {
            after: HELD_AT,
            gate: gate.clone(),
        };
        let download = Download::start(held).await;
        let id = download.add().await;
        until(|| async { download.written(id).await == HELD_AT }).await;

        download.sample_at(STALL_AFTER - SECOND).await;
        assert_eq!(download.statuses(id).await, [ConnectionStatus::Downloading]);
        download.sample_at(STALL_AFTER).await;
        assert_eq!(download.statuses(id).await, [ConnectionStatus::Stalled]);
        download.sample_at(READ_TIMEOUT - NANO).await;
        assert_eq!(download.state(id).await, State::Active, "not yet timed out");
        assert_eq!(download.statuses(id).await, [ConnectionStatus::Stalled]);

        download.clock.advance_to(READ_TIMEOUT);
        let backoff = download.clock.sleeping(is_backoff).await;
        assert_eq!(download.state(id).await, State::Waiting);
        download.clock.advance_to(backoff.due);
        until(|| async { download.state(id).await == State::Complete }).await;

        let resumed_from = format!("bytes={HELD_AT}-{}", SIZE - 1);
        let full = format!("bytes=0-{}", SIZE - 1);
        let probe = "bytes=0-0".to_owned();
        assert_eq!(
            download.ranges_asked(),
            [Some(probe.clone()), Some(full), Some(probe), Some(resumed_from)]
        );
        let file = download.folder.path().join("data.bin");
        assert_eq!(std::fs::read(file).expect("downloaded file"), download.body);
        gate.open();
    })
    .await;
}

#[tokio::test]
async fn a_connection_stalls_only_while_nothing_arrives() {
    guarded(async {
        let gate = Gate::new();
        let held = Fault::Held {
            after: HELD_AT,
            gate: gate.clone(),
        };
        let download = Download::start(held).await;
        let id = download.add().await;
        until(|| async { download.written(id).await == HELD_AT }).await;

        let mut written = HELD_AT;
        for step in 1..=8_u32 {
            let at = (STALL_AFTER - SECOND) * step;
            download.sample_at(at).await;
            assert_eq!(
                download.statuses(id).await,
                [ConnectionStatus::Downloading],
                "at {at:?}"
            );
            gate.release(FRAMES_PER_BLOCK);
            written += BLOCK;
            until(|| async { download.written(id).await == written }).await;
        }

        let last_bytes = (STALL_AFTER - SECOND) * 8;
        download.sample_at(last_bytes + STALL_AFTER).await;
        assert_eq!(download.statuses(id).await, [ConnectionStatus::Stalled]);
        gate.release(FRAMES_PER_BLOCK);
        until(|| async { download.written(id).await == written + BLOCK }).await;
        download.sample_at(last_bytes + STALL_AFTER + SECOND).await;
        assert_eq!(download.statuses(id).await, [ConnectionStatus::Downloading]);

        assert_eq!(download.server.requests().len(), 2, "no request timed out");
        gate.open();
        until(|| async { download.state(id).await == State::Complete }).await;
        let file = download.folder.path().join("data.bin");
        assert_eq!(std::fs::read(file).expect("downloaded file"), download.body);
    })
    .await;
}

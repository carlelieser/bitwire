//! F-2.1 acceptance: against a server that caps each connection at a fixed
//! rate, N connections download at no less than 0.9 × N times that rate, and
//! never more than N requests run at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_runtime::TokioClock;
use bw_testkit::fakes::{MemoryState, RecordingSink};
use bw_testkit::server::{FaultServer, Resource};

const MIB: u64 = 1024 * 1024;
const RATE: u64 = MIB;
const CONNECTIONS: usize = 4;
/// Six seconds at full speed, so starting up costs little of the tenth allowed.
const SIZE: u64 = 24 * MIB;

async fn engine(folder: &std::path::Path) -> Engine {
    let ports = Ports {
        state: Arc::new(MemoryState::default()),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new().expect("client builds"))],
        clock: Arc::new(TokioClock),
        events: Arc::new(RecordingSink::default()),
    };
    let settings = Settings {
        connections_per_job: CONNECTIONS,
        min_segment: 512 * 1024,
        ..Settings::new(folder.to_owned())
    };
    Engine::start(ports, settings).await.expect("engine starts")
}

async fn wait_until_complete(engine: &Engine, id: JobId) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        let job = engine.job(id).await.expect("job");
        assert!(
            !matches!(job.state, State::Failed { .. }),
            "the download failed: {job:?}"
        );
        if job.state == State::Complete {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the download did not finish in time");
}

#[tokio::test(flavor = "multi_thread")]
async fn n_capped_connections_reach_nine_tenths_of_n_times_the_cap() {
    let server = FaultServer::start().await;
    let data: Vec<u8> = (0..SIZE).map(|offset| (offset % 251) as u8).collect();
    server.serve("/data.bin", Resource::new(data.clone()));
    server.limit_rate(Some(RATE));
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(folder.path()).await;

    let started = Instant::now();
    let add = AddJob {
        input: Locator::Url(server.url("/data.bin")),
        directory: None,
        queue: None,
    };
    let job = engine.add(add).await.expect("add");
    wait_until_complete(&engine, job.id).await;
    let elapsed = started.elapsed();

    let floor = 0.9 * CONNECTIONS as f64 * RATE as f64;
    let speed = SIZE as f64 / elapsed.as_secs_f64();
    assert!(
        speed >= floor,
        "{speed:.0} B/s is under 0.9 × {CONNECTIONS} × {RATE} B/s"
    );
    let in_flight = server.connections().peak_in_flight;
    assert!(
        in_flight <= CONNECTIONS as u64,
        "{in_flight} requests ran at once"
    );
    let written = std::fs::read(folder.path().join("data.bin")).expect("downloaded file");
    assert!(written == data, "the file differs from the source");
}

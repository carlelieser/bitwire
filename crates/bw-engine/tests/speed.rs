//! F-2.1 acceptance: against a server that caps each connection at a fixed
//! rate, N connections download at no less than 0.9 × N times that rate, and
//! never more than N requests run at once. The speed is measured between
//! the first and the last tenth of the bytes, so setting up the job and
//! finishing the file, which a shared runner may stall, do not count.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_runtime::TokioClock;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, RecordingSink};
use bw_testkit::server::{FaultServer, Resource};

const MIB: u64 = 1024 * 1024;
const RATE: u64 = MIB;
const CONNECTIONS: usize = 4;
/// Six seconds at full speed; the measured middle lasts about five.
const SIZE: u64 = 24 * MIB;

async fn engine(folder: &std::path::Path) -> Engine {
    let ports = Ports {
        state: Arc::new(MemoryState::default()),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(
            HttpProtocol::new(Arc::new(TokioClock)).expect("client builds"),
        )],
        clock: Arc::new(TokioClock),
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
    };
    let settings = Settings {
        connections_per_job: CONNECTIONS,
        min_segment: 512 * 1024,
        ..Settings::new(folder.to_owned())
    };
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts")
}

/// When the download had written a byte count, polled as it runs.
#[derive(Clone, Copy)]
struct Mark {
    at: Instant,
    written: u64,
}

async fn written(engine: &Engine, id: JobId) -> u64 {
    let segments = engine.segments(id).await.expect("segments");
    segments
        .complete
        .iter()
        .map(|range| range.end - range.start)
        .sum()
}

/// Polls the download until it completes; returns the first marks at which
/// it had written at least each of `thresholds`.
async fn watch(engine: &Engine, id: JobId, thresholds: [u64; 2]) -> [Mark; 2] {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut marks: [Option<Mark>; 2] = [None; 2];
    while Instant::now() < deadline {
        let job = engine.job(id).await.expect("job");
        assert!(
            !matches!(job.state, State::Failed { .. }),
            "the download failed: {job:?}"
        );
        let mark = Mark {
            at: Instant::now(),
            written: written(engine, id).await,
        };
        for (slot, threshold) in marks.iter_mut().zip(thresholds) {
            let is_reached = mark.written >= threshold;
            if slot.is_none() && is_reached {
                *slot = Some(mark);
            }
        }
        if let (State::Complete, [Some(first), Some(last)]) = (job.state, marks) {
            return [first, last];
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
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

    let add = AddJob {
        input: Locator::Url(server.url("/data.bin")),
        directory: None,
        queue: None,
    };
    let job = engine.add(add).await.expect("add");
    let [first, last] = watch(&engine, job.id, [SIZE / 10, SIZE * 9 / 10]).await;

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
    let written = std::fs::read(folder.path().join("data.bin")).expect("downloaded file");
    assert!(written == data, "the file differs from the source");
}

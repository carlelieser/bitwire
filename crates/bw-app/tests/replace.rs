//! Slow-connection replacement (ARCHITECTURE §7.2): a connection far below
//! the median speed hands the rest of its range to a new connection.
//!
//! Two connections split the four blocks. At a tick the second has read one
//! chunk and the first far more, so the second is retired and its range,
//! cut mid-block, goes to a third connection.

mod support;

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_app::{AddJob, Engine, Layers, Ports, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, RecordingSink};
use support::held::{HeldStorage, TickClock};
use support::{BLOCK, GatedProtocol, URL, body, folder, until};

const CUT: u64 = 2 * BLOCK + 4096;

struct Replacing {
    engine: Engine,
    protocol: Arc<GatedProtocol>,
    storage: Arc<HeldStorage>,
    clock: Arc<TickClock>,
}

/// Where the protocol's gate and the held write are.
struct Holds {
    gate_at: u64,
    write_at: u64,
}

async fn start(holds: Holds) -> Replacing {
    let memory = Arc::new(MemoryStorage::default().with_folder(folder()));
    let storage = Arc::new(HeldStorage::holding_write_at(memory, holds.write_at));
    let protocol = Arc::new(GatedProtocol::gated_at(holds.gate_at));
    let clock = Arc::new(TickClock::new());
    let ports = Ports {
        state: Arc::new(MemoryState::default()),
        storage: storage.clone(),
        protocols: vec![protocol.clone()],
        clock: clock.clone(),
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
    };
    let settings = Settings {
        connections_per_job: 2,
        min_segment: 2 * BLOCK,
        tuning: Tuning {
            sample_every: TickClock::LONG,
            slow_for: Duration::ZERO,
            ..Tuning::default()
        },
        ..support::settings()
    };
    let engine = Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts");
    Replacing {
        engine,
        protocol,
        storage,
        clock,
    }
}

async fn add(replacing: &Replacing) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = replacing.engine.add(add).await.expect("add");
    until("both connections held", || {
        replacing.protocol.at_gate() == 1 && replacing.storage.has_held()
    })
    .await;
    job.id
}

#[tokio::test]
async fn a_range_cut_mid_block_is_completed_by_its_new_connection() {
    // The second connection waits at the gate after its first chunk; the
    // first waits on a write two chunks before its end.
    let holds = Holds {
        gate_at: CUT - 1,
        write_at: 2 * BLOCK - 3 * 4096,
    };
    let replacing = start(holds).await;
    let id = add(&replacing).await;

    replacing.clock.tick();
    until("the new connection", || replacing.protocol.opens().len() == 3).await;
    replacing.protocol.release();
    replacing.storage.release();

    assert_finished_without_retry(&replacing, id).await;
}

#[tokio::test]
async fn a_retired_connection_finishes_its_write_before_its_range_moves_on() {
    // The second connection's first write is held; the first waits at the
    // gate two chunks before its end.
    let holds = Holds {
        gate_at: 2 * BLOCK - 2 * 4096,
        write_at: 2 * BLOCK,
    };
    let replacing = start(holds).await;
    let id = add(&replacing).await;

    replacing.clock.tick();
    replacing.protocol.release();
    until_written(&replacing, id, 0..2 * BLOCK).await;
    until("only the retired connection open", || {
        replacing.protocol.live(URL) == 1
    })
    .await;
    replacing.storage.release();

    assert_finished_without_retry(&replacing, id).await;
}

async fn assert_finished_without_retry(replacing: &Replacing, id: JobId) {
    assert_eq!(until_terminal(replacing, id).await, State::Complete);
    assert_eq!(
        replacing.protocol.opens(),
        vec![0..2 * BLOCK, 2 * BLOCK..4 * BLOCK, CUT..4 * BLOCK],
        "two opens and one replacement, no retry"
    );
    let file = replacing.storage.inner.file(&folder().join("file.bin"));
    assert!(file.as_deref() == Some(&body()[..]), "the file differs");
}

/// Polls until `range` is written, for at most five seconds.
async fn until_written(replacing: &Replacing, id: JobId, range: Range<u64>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let segments = replacing.engine.segments(id).await.expect("segments");
        let is_written = segments
            .complete
            .iter()
            .any(|done| done.start <= range.start && range.end <= done.end);
        if is_written {
            return;
        }
        assert!(Instant::now() < deadline, "{range:?} never written: {segments:?}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

/// Polls until the job ends, for at most five seconds.
async fn until_terminal(replacing: &Replacing, id: JobId) -> State {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let job = replacing.engine.job(id).await.expect("job");
        if job.state.is_terminal() {
            return job.state;
        }
        assert!(Instant::now() < deadline, "the job never ended: {job:?}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

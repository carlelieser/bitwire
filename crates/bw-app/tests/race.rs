//! The endgame race (ARCHITECTURE §7.2) when the raced connection claims
//! the last bytes before its racer starts.

mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bw_app::{AddJob, Engine, Layers, Ports, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, RecordingSink};
use support::held::{HeldStorage, TickClock};
use support::{BLOCK, GatedProtocol, URL, body, folder, until};

const LAST_CHUNK: u64 = 4 * BLOCK - 4096;

struct Race {
    engine: Engine,
    protocol: Arc<GatedProtocol>,
    storage: Arc<HeldStorage>,
    clock: Arc<TickClock>,
}

/// One connection held before the last chunk, a write of that chunk held,
/// and a sample that waits for a tick.
async fn start() -> Race {
    let memory = Arc::new(MemoryStorage::default().with_folder(folder()));
    let storage = Arc::new(HeldStorage::holding_write_at(memory, LAST_CHUNK));
    let protocol = Arc::new(GatedProtocol::gated_at(LAST_CHUNK - 1));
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
        tuning: Tuning {
            sample_every: TickClock::LONG,
            ..Tuning::default()
        },
        ..support::settings()
    };
    let engine = Engine::start(ports, settings, Layers::default())
        .await
        .expect("engine starts");
    Race {
        engine,
        protocol,
        storage,
        clock,
    }
}

#[tokio::test]
async fn a_racer_whose_range_was_claimed_opens_nothing_and_waits_for_the_write() {
    let race = start().await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = race.engine.add(add).await.expect("add");
    until("the connection at the last chunk", || {
        race.protocol.at_gate() == 1
    })
    .await;

    // The sample races the last chunk; the connection, woken next, claims
    // it before the racer starts, and its write is held.
    race.clock.tick();
    race.protocol.release();
    until("the held write", || race.storage.has_held()).await;
    race.storage.release();

    let done = until_terminal(&race, job.id).await;
    assert_eq!(done, State::Complete);
    assert_eq!(race.protocol.opens(), vec![0..4 * BLOCK], "one open, no retry");
    let file = race.storage.inner.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

/// Polls until the job ends, for at most five seconds.
async fn until_terminal(race: &Race, id: JobId) -> State {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let job = race.engine.job(id).await.expect("job");
        if job.state.is_terminal() {
            return job.state;
        }
        assert!(Instant::now() < deadline, "the job never ended: {job:?}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

//! The endgame race (ARCHITECTURE §7.2) when the raced connection claims
//! the last bytes before its racer starts.

use crate::support;

use std::sync::Arc;

use crate::support::held::{HeldStorage, TickClock};
use crate::support::{BLOCK, GatedProtocol, URL, Watch, body, folder};
use bw_app::{AddJob, Engine, Layers, Ports, Settings, Tuning};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_testkit::fakes::{FakeNetEnv, MemoryState, MemoryStorage, RecordingSink};

const LAST_CHUNK: u64 = 4 * BLOCK - 4096;

struct Race {
    engine: Engine,
    protocol: Arc<GatedProtocol>,
    state: Arc<MemoryState>,
    storage: Arc<HeldStorage>,
    clock: Arc<TickClock>,
}

impl Race {
    fn watch(&self) -> Watch {
        let sources = vec![
            self.state.commits(),
            self.protocol.changes(),
            self.storage.held(),
            self.clock.woke(),
        ];
        Watch::new(sources)
    }

    async fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let look = async || {
            if condition() {
                Ok(())
            } else {
                Err("nothing".to_owned())
            }
        };
        self.watch().until(what, look).await;
    }
}

/// One connection held before the last chunk, a write of that chunk held,
/// and a sample that waits for a tick.
async fn start() -> Race {
    let memory = Arc::new(MemoryStorage::default().with_folder(folder()));
    let storage = Arc::new(HeldStorage::holding_write_at(memory, LAST_CHUNK));
    let protocol = Arc::new(GatedProtocol::gated_at(LAST_CHUNK - 1));
    let clock = Arc::new(TickClock::new());
    let state = Arc::new(MemoryState::default());
    let ports = Ports {
        plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: state.clone(),
        storage: storage.clone(),
        protocols: vec![protocol.clone()],
        clock: clock.clone(),
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        instance: bw_testkit::fakes::TEST_INSTANCE,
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
        state,
        storage,
        clock,
    }
}

#[tokio::test(start_paused = true)]
async fn a_racer_whose_range_was_claimed_opens_nothing_and_waits_for_the_write() {
    let race = start().await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = race.engine.add(add).await.expect("add");
    race.until("the connection at the last chunk", || {
        race.protocol.at_gate() == 1
    })
    .await;

    // The sample races the last chunk; the connection, woken next, claims
    // it before the racer starts, and its write is held.
    race.clock.tick();
    race.protocol.release();
    race.until("the held write", || race.storage.has_held()).await;
    race.storage.release();

    let done = until_terminal(&race, job.id).await;
    assert_eq!(done, State::Complete);
    assert_eq!(race.protocol.opens(), vec![0..4 * BLOCK], "one open, no retry");
    let file = race.storage.inner.file(&folder().join("file.bin"));
    assert_eq!(file.as_deref(), Some(&body()[..]));
}

/// Waits until the job ends.
async fn until_terminal(race: &Race, id: JobId) -> State {
    let look = async || {
        let job = race.engine.job(id).await.expect("job");
        if job.state.is_terminal() {
            Ok(job.state)
        } else {
            Err(format!("{job:?}"))
        }
    };
    race.watch().until("the job end", look).await
}

//! The engine and server config a test connection is served by.

use std::sync::Arc;

use bw_app::{Engine, Layers, Ports, Settings};
use bw_core::api::events::SUBSCRIBER_BUFFER;
use bw_core::ports::{DomainEvent, DrivesPort, EventSink, PluginsPort};
use bw_rpc::{Bounds, ServerConfig};
use bw_testkit::fakes::{FakeDrives, MemoryCredentials, MemoryState, MemoryStorage, PausedClock};
use tokio::sync::broadcast;

use super::{CAPTURE_TOKEN, Example, SCHEMA_VERSION, TOKEN, folder};

struct Broadcast(broadcast::Sender<DomainEvent>);

impl EventSink for Broadcast {
    fn publish(&self, event: DomainEvent) {
        let _ = self.0.send(event);
    }
}

/// What a test's engine and server start with besides their protocol and
/// storage.
#[derive(Default)]
pub struct Setup {
    /// Where the engine keeps its request-context key.
    pub credentials: Arc<MemoryCredentials>,
    /// Read over the default settings.
    pub layers: Layers,
    pub bounds: Bounds,
    /// The jobs and queues the engine finds as it starts.
    pub state: Arc<MemoryState>,
    /// How many events each subscriber's buffer holds; the engine's
    /// `SUBSCRIBER_BUFFER` when absent.
    pub subscriber_buffer: Option<usize>,
    /// The plugins the engine runs; none when absent.
    pub plugins: Option<Arc<dyn PluginsPort>>,
    /// The system's drive letters; every one local when absent.
    pub drives: Option<Arc<dyn DrivesPort>>,
}

/// A server for an engine over `protocol` and `storage`.
pub async fn server(protocol: Arc<Example>, storage: Arc<MemoryStorage>) -> Arc<ServerConfig> {
    boot(protocol, storage, Setup::default()).await
}

/// A server for an engine over `protocol` and `storage`, started with `setup`.
pub async fn boot(protocol: Arc<Example>, storage: Arc<MemoryStorage>, setup: Setup) -> Arc<ServerConfig> {
    let (sender, _) = broadcast::channel(setup.subscriber_buffer.unwrap_or(SUBSCRIBER_BUFFER));
    let credentials = setup.credentials;
    let ports = Ports {
        plugins: setup.plugins.unwrap_or_else(no_plugins),
        state: setup.state,
        storage,
        protocols: vec![protocol],
        clock: Arc::new(PausedClock::default()),
        events: Arc::new(Broadcast(sender.clone())),
        net_env: Arc::new(bw_testkit::fakes::FakeNetEnv::default()),
        verifiers: vec![Arc::new(bw_testkit::fakes::FnvVerifier::default())],
        credentials,
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: setup.drives.unwrap_or_else(|| Arc::new(FakeDrives::default())),
        instance: bw_testkit::fakes::TEST_INSTANCE,
    };
    let engine = Engine::start(ports, Settings::new(folder()), setup.layers)
        .await
        .expect("engine starts");
    Arc::new(ServerConfig {
        token: TOKEN.into(),
        capture_token: CAPTURE_TOKEN.into(),
        engine_version: "9.9.9".into(),
        schema_version: SCHEMA_VERSION,
        engine,
        events: Arc::new(move || sender.subscribe()),
        shutdown: tokio::sync::watch::Sender::new(false),
        bounds: setup.bounds,
    })
}

fn no_plugins() -> Arc<dyn PluginsPort> {
    Arc::new(bw_testkit::fakes::NoPlugins::default())
}

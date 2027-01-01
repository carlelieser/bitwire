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

#[derive(Default)]
pub struct Setup {
    pub credentials: Arc<MemoryCredentials>,
    pub layers: Layers,
    pub bounds: Bounds,
    pub state: Arc<MemoryState>,
    /// The engine's `SUBSCRIBER_BUFFER` when absent.
    pub subscriber_buffer: Option<usize>,
    /// None when absent.
    pub plugins: Option<Arc<dyn PluginsPort>>,
    /// Every drive is local when absent.
    pub drives: Option<Arc<dyn DrivesPort>>,
}

pub async fn server(protocol: Arc<Example>, storage: Arc<MemoryStorage>) -> Arc<ServerConfig> {
    boot(protocol, storage, Setup::default()).await
}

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
        data_dir: None,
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
        clients: tokio::sync::watch::Sender::new(0),
        bounds: setup.bounds,
    })
}

fn no_plugins() -> Arc<dyn PluginsPort> {
    Arc::new(bw_testkit::fakes::NoPlugins::default())
}

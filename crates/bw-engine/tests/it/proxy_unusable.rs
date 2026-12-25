//! Manual proxy mode without a host or port, end to end over the real
//! HTTP adapter (ARCHITECTURE §12.4): set by the policy or a variable, the
//! engine starts and a download from a host the proxy would carry fails as
//! `network` / `proxy_not_set` with no connection and no lookup: the
//! server, which counts every connection it accepts, accepts none, and the
//! resolver, which knows the host as the server's address, is asked
//! nothing. The failure is retried: once a host and port are set, the next
//! attempt goes through the proxy. The clock moves only when a test moves
//! it.

use std::ffi::OsString;
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::{HttpProtocol, NameLookup};
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, ManagedPolicy, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};
use bw_testkit::server::{FakeProxy, FaultServer, ProxyAnswer, ProxyProtocol, Resource};
use serde_json::{Value, json};
use url::Url;

use crate::support::until;

/// A host that is neither loopback nor bypassed, so the proxy would carry it.
const TARGET: &str = "files.example";
const PATH: &str = "/data.bin";
const BODY: &[u8] = b"sent through the proxy";
/// Past any backoff the default retry settings choose.
const PAST_THE_BACKOFF: Duration = Duration::from_secs(60 * 60);

/// How a job ended: its failure's kind and detail.
type Outcome = (Option<JobErrorKind>, Option<FailureDetail>);

const CLOSED: Outcome = (Some(JobErrorKind::Network), Some(FailureDetail::ProxyNotSet));

/// Knows [`TARGET`] as `127.0.0.1`, where the server listens, and no other
/// name; records every name it is asked for.
#[derive(Debug, Default)]
struct Lookups {
    asked: Mutex<Vec<String>>,
}

impl Lookups {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("lookups lock").clone()
    }
}

#[async_trait]
impl NameLookup for Lookups {
    async fn lookup(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        self.asked.lock().expect("lookups lock").push(host.to_owned());
        match host == TARGET {
            true => Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]),
            false => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

fn manual_by_policy() -> Layers {
    let Value::Object(values) = json!({ "proxy.mode": "manual" }) else {
        panic!("an object");
    };
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values,
        ..ManagedPolicy::default()
    };
    Layers {
        policy: Some(policy),
        ..Layers::default()
    }
}

/// An engine over the real HTTP adapter, whose names `lookups` knows, and
/// a server that counts the connections it accepts.
struct Run {
    engine: Engine,
    clock: Arc<ManualClock>,
    server: FaultServer,
    lookups: Arc<Lookups>,
    _folder: tempfile::TempDir,
}

impl Run {
    /// Under `layers` with `state` stored, a job trying at most
    /// `max_attempts` times.
    async fn start(layers: Layers, state: Arc<MemoryState>, max_attempts: u32) -> Self {
        let server = FaultServer::start().await;
        server.serve(PATH, Resource::new(BODY));
        let folder = tempfile::tempdir().expect("temp dir");
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let lookups = Arc::new(Lookups::default());
        let http = HttpProtocol::over(lookups.clone(), Vec::new(), clock.clone()).expect("client builds");
        let ports = Ports {
            plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state,
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(http)],
            clock: clock.clone(),
            events: Arc::new(RecordingSink::default()),
            net_env: Arc::new(FakeNetEnv::default()),
            drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
            verifiers: Vec::new(),
            credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
            random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
            trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        };
        let settings = Settings {
            max_attempts,
            ..Settings::new(folder.path().to_owned())
        };
        let engine = match Engine::start(ports, settings, layers).await {
            Ok(engine) => engine,
            Err(refused) => panic!("the engine refused to start: {refused}"),
        };
        Self {
            engine,
            clock,
            server,
            lookups,
            _folder: folder,
        }
    }

    /// The server's file, named by [`TARGET`].
    fn source(&self) -> Url {
        let mut url = self.server.url(PATH);
        url.set_host(Some(TARGET)).expect("a host name");
        url
    }

    async fn add(&self) -> JobId {
        let add = AddJob {
            input: Locator::Url(self.source()),
            directory: None,
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    async fn state(&self, id: JobId) -> State {
        self.engine.job(id).await.expect("job").state
    }

    async fn ended(&self, id: JobId) -> Outcome {
        until(|| async { self.state(id).await.is_terminal() }).await;
        let job = self.engine.job(id).await.expect("job");
        let kind = match job.state {
            State::Failed(failure) => Some(failure.kind),
            _ => None,
        };
        (kind, job.error_detail)
    }

    /// A download under `layers` with `state` stored fails closed at its
    /// only attempt, and nothing is connected to or looked up.
    async fn closed_download(layers: Layers, state: Arc<MemoryState>) {
        let run = Self::start(layers, state, 0).await;
        let id = run.add().await;

        let outcome = run.ended(id).await;

        assert_eq!(outcome, CLOSED);
        assert_eq!(run.server.connections().accepted, 0);
        assert_eq!(run.lookups.asked(), Vec::<String>::new());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_manual_mode_without_a_host_fails_a_download_without_connecting() {
    Run::closed_download(manual_by_policy(), Arc::default()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_manual_mode_with_a_stored_host_alone_fails_a_download_without_connecting() {
    let state = Arc::new(MemoryState::default());
    let host = StateWrite::PutSetting {
        key: "proxy.manual.host".to_owned(),
        value: "\"10.0.0.1\"".to_owned(),
    };
    state.commit(vec![host]).await.expect("store");

    Run::closed_download(manual_by_policy(), state).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_variable_manual_mode_without_a_host_fails_a_download_without_connecting() {
    let layers = Layers {
        environment: vec![("BITWIRE_PROXY_MODE".to_owned(), OsString::from("manual"))],
        ..Layers::default()
    };

    Run::closed_download(layers, Arc::default()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn once_a_host_and_port_are_set_the_next_attempt_goes_through_the_proxy() {
    let run = Run::start(manual_by_policy(), Arc::default(), 10).await;
    let upstream = run.server.url(PATH).socket_addrs(|| None).expect("an address")[0];
    let proxy = FakeProxy::start(ProxyProtocol::Http, upstream, ProxyAnswer::Tunnel).await;
    let id = run.add().await;
    let is_settled = || async {
        let state = run.state(id).await;
        state == State::Waiting || state.is_terminal()
    };
    until(is_settled).await;
    assert_eq!(run.state(id).await, State::Waiting, "retried, not failed");
    let host_and_port = SettingsPatch {
        proxy_host: Some(Some("127.0.0.1".to_owned())),
        proxy_port: Some(Some(proxy.address().port())),
        ..SettingsPatch::default()
    };
    run.engine.patch_settings(&host_and_port).await.expect("accepted");

    run.clock.advance(PAST_THE_BACKOFF);

    until(|| async { run.state(id).await == State::Complete }).await;
    assert!(!proxy.asked().is_empty(), "the proxy carried the download");
}
